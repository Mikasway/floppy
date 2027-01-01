/* What runtime.c and direct.c tell Rust of a frame, beside the achievements earned. */
#ifndef SLOT_RUNTIME_H
#define SLOT_RUNTIME_H
#include "rc_runtime.h"
#include <stdint.h>

#define SLOT_CHALLENGES 6
typedef struct {
    uint32_t challenge_count;
    uint32_t challenges[SLOT_CHALLENGES];
    uint32_t progress_id;
    char progress[32];
    uint32_t valid;
} slot_indicators;

/* Fills the challenges and the text of `progress_id` from the state after a frame. */
void slot_ra_indicate(rc_runtime_t *runtime, slot_indicators *indicators);

#endif
