#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct slot_ds slot_ds;

#define SLOT_DS_ABI 1
#define SLOT_DS_W 256
#define SLOT_DS_H 384

uint32_t slot_ds_abi(void);
double slot_ds_fps(void);
double slot_ds_sample_rate(void);

slot_ds* slot_ds_open(const char* bios_dir);
/* The language of the console's settings, before slot_ds_load: 1 English, 2 French, 3 German,
   4 Italian, 5 Spanish. The player's own firmware.bin keeps the one it was set to. */
void slot_ds_set_language(slot_ds* ds, int language);
int slot_ds_load(slot_ds* ds, const char* rom);
void slot_ds_reset(slot_ds* ds);
void slot_ds_run_frame(slot_ds* ds, uint16_t buttons, uint8_t touch_x, uint8_t touch_y, int touch_down, int lid_shut);
void slot_ds_skip_draw(slot_ds* ds, int skip);
const uint32_t* slot_ds_screens(slot_ds* ds);
size_t slot_ds_take_audio(slot_ds* ds, int16_t* dst, size_t max_frames);

/* What RetroAchievements reads: part 0 the DS's 4 MB of main RAM, part 1 the 16 KB data TCM.
   NULL and 0 for any other part. The memory lives until slot_ds_close. */
const uint8_t* slot_ds_ram(slot_ds* ds, int part, size_t* n);

/* Whether this ROM has a code to skip stylus drawing, and how to switch it on or off. */
int slot_ds_drawing_code(slot_ds* ds);
void slot_ds_set_drawing_code(slot_ds* ds, int on);

/* The code built in for this very ROM that gives its character to a stick, off until it is set:
   0 none, 1 the left stick, 2 the right one too, to aim. */
int slot_ds_stick_code(slot_ds* ds);
void slot_ds_set_stick_code(slot_ds* ds, int on);
/* For the next frames, while the code is on: -32768..32767, right and down positive. */
void slot_ds_set_sticks(slot_ds* ds, int16_t lx, int16_t ly, int16_t rx, int16_t ry);

size_t slot_ds_save_size(slot_ds* ds);
size_t slot_ds_save_read(slot_ds* ds, uint8_t* dst, size_t n);
int slot_ds_save_write(slot_ds* ds, const uint8_t* src, size_t n);
int slot_ds_save_dirty(slot_ds* ds);

size_t slot_ds_state_save(slot_ds* ds, const uint8_t** out);
int slot_ds_state_load(slot_ds* ds, const uint8_t* src, size_t n);

void slot_ds_close(slot_ds* ds);

#ifdef __cplusplus
}
#endif
