/* A frame evaluated on the core's own memory, for a console too big to copy. Unlike runtime.c,
 * where one unreadable address resets the whole game, only the achievements that depend on it
 * are held back: a game with pointers has a loose one now and then. */
#include "runtime.h"
#include "rcheevos/rc_internal.h"
#include <stddef.h>
#include <string.h>

typedef struct {
    uint32_t start;
    size_t len;
    const uint8_t *data;
} slot_region;

typedef struct {
    const slot_region *regions;
    size_t region_count;
    uint32_t *earned;
    size_t capacity, count;
    int missed;
    slot_indicators *indicators;
} slot_direct;

/* The runtime's event/validation callbacks have no userdata argument. */
static _Thread_local slot_direct *current;

static const uint8_t *at(uint32_t address, uint32_t bytes) {
    for (size_t i = 0; i < current->region_count; ++i) {
        const slot_region *region = &current->regions[i];
        const uint32_t offset = address - region->start;
        if (address >= region->start && offset < region->len && bytes <= region->len - offset)
            return region->data + offset;
    }
    return NULL;
}

static int readable(uint32_t address) {
    if (at(address, 1)) return 1;
    current->missed = 1;
    return 0;
}

static uint32_t peek(uint32_t address, uint32_t bytes, void *unused) {
    const uint8_t *from = at(address, bytes);
    uint32_t value = 0, i;
    (void)unused;
    if (!from) {
        current->missed = 1;
        return 0;
    }
    for (i = 0; i < bytes; ++i) value |= (uint32_t)from[i] << (8 * i);
    return value;
}

static void event(const rc_runtime_event_t *ev) {
    if (ev->type == RC_RUNTIME_EVENT_ACHIEVEMENT_TRIGGERED && current->count < current->capacity)
        current->earned[current->count++] = ev->id;
    if (ev->type == RC_RUNTIME_EVENT_ACHIEVEMENT_PROGRESS_UPDATED)
        current->indicators->progress_id = ev->id;
}

/* A value of this frame that came from no memory. `changed` is 0 or 1 to rcheevos, and is put
 * back with the rest of the value before it looks again. */
#define MISSING 0x80

static int operand_missing(const rc_operand_t *op) {
    if (op->type == RC_OPERAND_RECALL ? !rc_operand_type_is_memref(op->memref_access_type)
                                      : !rc_operand_type_is_memref(op->type))
        return 0;
    return op->value.memref && (op->value.memref->value.changed & MISSING);
}

static uint32_t width(uint8_t size) {
    switch (rc_memref_shared_size(size)) {
        case RC_MEMSIZE_8_BITS: return 1;
        case RC_MEMSIZE_16_BITS: return 2;
        default: return 4;
    }
}

/* Parents come before what is made of them, as rc_update_memref_values needs them to. */
static int modified_missing(const rc_modified_memref_t *memref) {
    rc_typed_value_t value, offset;
    if (operand_missing(&memref->parent) || operand_missing(&memref->modifier)) return 1;
    if (memref->modifier_type != RC_OPERATOR_INDIRECT_READ) return 0;
    rc_evaluate_operand(&value, &memref->parent, NULL);
    rc_evaluate_operand(&offset, &memref->modifier, NULL);
    rc_typed_value_add(&value, &offset);
    rc_typed_value_convert(&value, RC_VALUE_TYPE_UNSIGNED);
    return !at(value.value.u32, width(memref->memref.value.size));
}

static int condset_missing(const rc_condset_t *set) {
    const rc_condition_t *cond;
    for (; set; set = set->next)
        for (cond = set->conditions; cond; cond = cond->next)
            if (operand_missing(&cond->operand1) || operand_missing(&cond->operand2)) return 1;
    return 0;
}

enum { SAVE, MARK, RESTORE };

static void each_value(rc_memrefs_t *memrefs, rc_memref_value_t *kept, int what) {
    rc_memref_list_t *plain;
    rc_modified_memref_list_t *modified;
    uint32_t i;
    for (plain = &memrefs->memrefs; plain; plain = plain->next)
        for (i = 0; i < plain->count; ++i, ++kept) {
            rc_memref_t *memref = &plain->items[i];
            if (what == SAVE) *kept = memref->value;
            else if (what == RESTORE) {
                if (memref->value.changed & MISSING) memref->value = *kept;
            } else if (!at(memref->address, width(memref->value.size)))
                memref->value.changed |= MISSING;
        }
    for (modified = &memrefs->modified_memrefs; modified; modified = modified->next)
        for (i = 0; i < modified->count; ++i, ++kept) {
            rc_modified_memref_t *memref = &modified->items[i];
            if (what == SAVE) *kept = memref->memref.value;
            else if (what == RESTORE) {
                if (memref->memref.value.changed & MISSING) memref->memref.value = *kept;
            } else if (modified_missing(memref))
                memref->memref.value.changed |= MISSING;
        }
}

/* No achievement that read missing memory is earned, nor keeps a hit or a delta from it. */
static void hold_back(rc_runtime_t *runtime, rc_memref_value_t *kept) {
    each_value(runtime->memrefs, kept, MARK);
    for (uint32_t i = 0; i < runtime->trigger_count; ++i) {
        rc_trigger_t *trigger = runtime->triggers[i].trigger;
        const uint32_t id = runtime->triggers[i].id;
        size_t from, to = 0;
        if (!trigger || trigger->state == RC_TRIGGER_STATE_DISABLED ||
            !(condset_missing(trigger->requirement) || condset_missing(trigger->alternative)))
            continue;
        rc_reset_trigger(trigger);
        for (from = 0; from < current->count; ++from)
            if (current->earned[from] != id) current->earned[to++] = current->earned[from];
        current->count = to;
        if (current->indicators->progress_id == id) current->indicators->progress_id = 0;
    }
    each_value(runtime->memrefs, kept, RESTORE);
}

/* How many bytes slot_ra_direct needs at `kept`, which Rust aligns to 8. */
size_t slot_ra_direct_room(const rc_runtime_t *runtime) {
    return (rc_memrefs_count_memrefs(runtime->memrefs) +
            (size_t)rc_memrefs_count_modified_memrefs(runtime->memrefs)) *
        sizeof(rc_memref_value_t);
}

size_t slot_ra_direct(rc_runtime_t *runtime, const slot_region *regions, size_t region_count,
                      void *kept, uint32_t *earned, size_t capacity,
                      slot_indicators *indicators) {
    slot_direct frame = { regions, region_count, earned, capacity, 0, 0, indicators };
    memset(indicators, 0, sizeof(*indicators));
    current = &frame;
    rc_runtime_validate_addresses(runtime, event, readable);
    each_value(runtime->memrefs, kept, SAVE);
    rc_runtime_do_frame(runtime, event, peek, NULL, NULL);
    if (frame.missed) hold_back(runtime, kept);
    current = NULL;
    indicators->valid = 1;
    slot_ra_indicate(runtime, indicators);
    return frame.count;
}

/* The rich presence, from what the last frame read. */
static uint32_t nothing(uint32_t address, uint32_t bytes, void *unused) {
    (void)address; (void)bytes; (void)unused;
    return 0;
}

void slot_ra_direct_presence(rc_runtime_t *runtime, char *text, size_t size) {
    rc_runtime_get_richpresence(runtime, text, size, nothing, NULL, NULL);
    text[size - 1] = 0;
}
