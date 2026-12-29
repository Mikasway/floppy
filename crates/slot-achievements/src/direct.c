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

/* A paused group is not looked at beyond its PauseIf, which come first. */
static int condset_missing(const rc_condset_t *set) {
    const rc_condition_t *cond;
    uint32_t left;
    if (!set) return 0;
    if (set->num_pause_conditions && set->is_paused) {
        cond = rc_condset_get_conditions((rc_condset_t *)set);
        for (left = set->num_pause_conditions; left; --left, ++cond)
            if (operand_missing(&cond->operand1) || operand_missing(&cond->operand2)) return 1;
        return 0;
    }
    for (cond = set->conditions; cond; cond = cond->next)
        if (operand_missing(&cond->operand1) || operand_missing(&cond->operand2)) return 1;
    return 0;
}

enum { SAVE, MARK, RESTORE, SKIP };

/* Returns the end of what it keeps, where the achievements are kept. */
static uint32_t *each_value(rc_memrefs_t *memrefs, rc_memref_value_t *kept, int what) {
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
    return (uint32_t *)kept;
}

static uint32_t *each_hit(rc_condset_t *set, uint32_t *kept, int what) {
    rc_condition_t *cond;
    for (; set; set = set->next)
        for (cond = set->conditions; cond; cond = cond->next, ++kept) {
            if (what == SAVE) *kept = cond->current_hits;
            if (what == RESTORE) cond->current_hits = *kept;
        }
    return kept;
}

/* What an achievement has counted so far. With SKIP, `kept` is only measured. */
static uint32_t *each_count(rc_trigger_t *trigger, uint32_t *kept, int what) {
    if (!trigger) return kept;
    if (what == SAVE) {
        kept[0] = trigger->measured_value;
        kept[1] = trigger->state;
        kept[2] = trigger->has_hits;
    } else if (what == RESTORE) {
        trigger->measured_value = kept[0];
        trigger->state = (uint8_t)kept[1];
        trigger->has_hits = (uint8_t)kept[2];
    }
    return each_hit(trigger->alternative, each_hit(trigger->requirement, kept + 3, what), what);
}

/* A reset read in memory that was there still counts: the frame a pointer is lost is often the
 * one of a death. Takes out of `kept`, the hits before the frame, what a ResetNextIf resets.
 * Yes if a ResetIf resets everything. Follows rc_condset_evaluate_condition_no_add_hits. */
static int was_reset(const rc_condset_t *set, uint32_t *kept) {
    int all = 0;
    for (; set; set = set->next) {
        const int paused = set->num_pause_conditions && set->is_paused;
        int missing = 0, and_next = 1, or_next = 0, reset_next = 0;
        const rc_condition_t *cond;
        for (cond = set->conditions; cond; cond = cond->next, ++kept) {
            int valid = cond->is_true & 1;
            if (paused) continue;
            missing |= operand_missing(&cond->operand1) || operand_missing(&cond->operand2);
            switch (cond->type) {
                case RC_CONDITION_ADD_SOURCE:
                case RC_CONDITION_SUB_SOURCE:
                case RC_CONDITION_ADD_ADDRESS:
                case RC_CONDITION_REMEMBER: continue;
                default: break;
            }
            valid = (valid && and_next) || or_next;
            if (reset_next) *kept = 0, valid = 0;
            else if (cond->required_hits) valid = *kept + (uint32_t)valid >= cond->required_hits;
            and_next = cond->type != RC_CONDITION_AND_NEXT || valid;
            or_next = cond->type == RC_CONDITION_OR_NEXT && valid;
            if (cond->type == RC_CONDITION_RESET_NEXT_IF) reset_next = valid && !missing;
            else if (cond->type != RC_CONDITION_AND_NEXT && cond->type != RC_CONDITION_OR_NEXT)
                reset_next = 0;
            if (cond->type == RC_CONDITION_RESET_IF && (cond->is_true & 2) && !missing) all = 1;
            if (!rc_condition_is_combining(cond)) missing = 0;
        }
    }
    return all;
}

static int counts_hits(const rc_condset_t *set) {
    const rc_condition_t *cond;
    for (; set; set = set->next)
        for (cond = set->conditions; cond; cond = cond->next)
            if (cond->type == RC_CONDITION_MEASURED && cond->required_hits) return 1;
    return 0;
}

/* Puts an achievement back as it was before the frame, or with nothing counted. */
static int put_back(rc_trigger_t *trigger, uint32_t *kept) {
    uint32_t *others = each_hit(trigger->requirement, kept + 3, SKIP);
    const int core = was_reset(trigger->requirement, kept + 3);
    const int reset = was_reset(trigger->alternative, others) || core;
    if (reset) {
        uint32_t *end = each_hit(trigger->alternative, others, SKIP);
        memset(kept + 3, 0, (size_t)(end - (kept + 3)) * sizeof(*kept));
        kept[2] = 0;
        if (kept[1] == RC_TRIGGER_STATE_PRIMED) kept[1] = RC_TRIGGER_STATE_ACTIVE;
        if (counts_hits(trigger->requirement) || counts_hits(trigger->alternative)) kept[0] = 0;
    }
    each_count(trigger, kept, RESTORE);
    return reset;
}

/* Looks again at an achievement without its unreadable alternative groups, which are not true:
 * one written for another region of the game must not stop the others. No if a group that could
 * have reset it is among them, or if none is left. They end up last: their order means nothing. */
static int earned_without(rc_trigger_t *trigger) {
    rc_condset_t *lost = NULL, **lost_end = &lost, **link = &trigger->alternative;
    int resets = 0, state = RC_TRIGGER_STATE_INACTIVE;
    while (*link) {
        rc_condset_t *set = *link;
        if (condset_missing(set)) {
            resets |= set->num_reset_conditions != 0;
            *link = set->next;
            set->next = NULL;
            *lost_end = set;
            lost_end = &set->next;
        } else
            link = &set->next;
    }
    if (trigger->alternative && !resets) state = rc_evaluate_trigger(trigger, peek, NULL, NULL);
    *link = lost;
    return state == RC_TRIGGER_STATE_TRIGGERED;
}

/* An achievement that read missing memory has not seen this frame: it is not earned, and its
 * counts and deltas are those of the frame before, unless it was reset. */
static void hold_back(rc_runtime_t *runtime, rc_memref_value_t *kept) {
    uint32_t *counts = each_value(runtime->memrefs, kept, MARK);
    for (uint32_t i = 0; i < runtime->trigger_count; ++i) {
        rc_trigger_t *trigger = runtime->triggers[i].trigger;
        const uint32_t id = runtime->triggers[i].id;
        uint32_t *mine = counts;
        const rc_condset_t *set;
        uint32_t measured;
        size_t from, to = 0;
        int core, missing, reset;
        counts = each_count(trigger, counts, SKIP);
        if (!trigger || trigger->state == RC_TRIGGER_STATE_DISABLED) continue;
        missing = core = condset_missing(trigger->requirement);
        for (set = trigger->alternative; set && !missing; set = set->next)
            missing = condset_missing(set);
        if (!missing) continue;
        measured = trigger->measured_value;
        reset = put_back(trigger, mine);
        for (from = 0; from < current->count; ++from)
            if (current->earned[from] != id) current->earned[to++] = current->earned[from];
        current->count = to;
        if (!core && !reset && earned_without(trigger) && current->count < current->capacity)
            current->earned[current->count++] = id;
        if (current->indicators->progress_id == id && trigger->measured_value != measured)
            current->indicators->progress_id = 0;
    }
    each_value(runtime->memrefs, kept, RESTORE);
}

/* How many bytes slot_ra_direct needs at `kept`, which Rust aligns to 8. */
size_t slot_ra_direct_room(const rc_runtime_t *runtime) {
    size_t counts = 0;
    for (uint32_t i = 0; i < runtime->trigger_count; ++i) {
        const rc_trigger_t *trigger = runtime->triggers[i].trigger;
        const rc_condset_t *set;
        const rc_condition_t *cond;
        if (!trigger) continue;
        counts += 3;
        for (set = trigger->requirement; set; set = set->next)
            for (cond = set->conditions; cond; cond = cond->next) ++counts;
        for (set = trigger->alternative; set; set = set->next)
            for (cond = set->conditions; cond; cond = cond->next) ++counts;
    }
    return (rc_memrefs_count_memrefs(runtime->memrefs) +
            (size_t)rc_memrefs_count_modified_memrefs(runtime->memrefs)) *
        sizeof(rc_memref_value_t) + counts * sizeof(uint32_t);
}

size_t slot_ra_direct(rc_runtime_t *runtime, const slot_region *regions, size_t region_count,
                      void *kept, uint32_t *earned, size_t capacity,
                      slot_indicators *indicators) {
    slot_direct frame = { regions, region_count, earned, capacity, 0, 0, indicators };
    memset(indicators, 0, sizeof(*indicators));
    current = &frame;
    rc_runtime_validate_addresses(runtime, event, readable);
    uint32_t *counts = each_value(runtime->memrefs, kept, SAVE);
    for (uint32_t i = 0; i < runtime->trigger_count; ++i)
        counts = each_count(runtime->triggers[i].trigger, counts, SAVE);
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
