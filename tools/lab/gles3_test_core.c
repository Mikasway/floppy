/* Tiny libretro fixture for the Linux libretro_gles3 example. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef void (*proc_t)(void);
typedef bool (*env_t)(unsigned, void *);
typedef void (*video_t)(const void *, unsigned, unsigned, size_t);
typedef void (*sample_t)(int16_t, int16_t);
typedef size_t (*batch_t)(const int16_t *, size_t);
typedef void (*poll_t)(void);
typedef int16_t (*input_t)(unsigned, unsigned, unsigned, unsigned);

struct geometry { unsigned w, h, max_w, max_h; float aspect; };
struct timing { double fps, rate; };
struct av_info { struct geometry geometry; struct timing timing; };
struct game_info { const char *path; const void *data; size_t len; const char *meta; };
struct render {
    int api;
    void (*reset)(void);
    uintptr_t (*framebuffer)(void);
    proc_t (*proc)(const char *);
    bool depth, stencil, bottom_left;
    unsigned major, minor;
    bool cache;
    void (*destroy)(void);
    bool debug;
};

static env_t env;
static video_t video;
static struct render hw;
static unsigned width, height, frame;
static void (*bind_framebuffer)(unsigned, unsigned);
static void (*clear_color)(float, float, float, float);
static void (*clear)(unsigned);
static void (*enable)(unsigned);
static void (*disable)(unsigned);
static void (*scissor)(int, int, int, int);
static const unsigned char *(*get_string)(unsigned);

enum {
    FRAMEBUFFER = 0x8d40, COLOR = 0x4000, DEPTH = 0x0100, STENCIL = 0x0400,
    SCISSOR = 0x0c11, RENDERER = 0x1f01, VERSION = 0x1f02,
};

static void check(bool passed, const char *message) {
    if (!passed) {
        fprintf(stderr, "%s\n", message);
        abort();
    }
}

static void reset_context(void) {
    bind_framebuffer = (void (*)(unsigned, unsigned))hw.proc("glBindFramebuffer");
    clear_color = (void (*)(float, float, float, float))hw.proc("glClearColor");
    clear = (void (*)(unsigned))hw.proc("glClear");
    enable = (void (*)(unsigned))hw.proc("glEnable");
    disable = (void (*)(unsigned))hw.proc("glDisable");
    scissor = (void (*)(int, int, int, int))hw.proc("glScissor");
    get_string = (const unsigned char *(*)(unsigned))hw.proc("glGetString");
    check(bind_framebuffer && clear_color && clear && enable && disable && scissor && get_string,
          "missing GLES entry point");
    check(get_string(VERSION) && hw.framebuffer(), "reset must see a current context and FBO");
    printf("reset: %s / %s\n", get_string(RENDERER), get_string(VERSION));
}

static void destroy_context(void) {
    check(get_string(VERSION) != NULL, "destroy must see a current context");
    puts("destroy: context current");
    get_string = NULL;
}

unsigned retro_api_version(void) { return 1; }
void retro_set_environment(env_t callback) { env = callback; }
void retro_set_video_refresh(video_t callback) { video = callback; }
void retro_set_audio_sample(sample_t callback) { (void)callback; }
void retro_set_audio_sample_batch(batch_t callback) { (void)callback; }
void retro_set_input_poll(poll_t callback) { (void)callback; }
void retro_set_input_state(input_t callback) { (void)callback; }
void retro_set_controller_port_device(unsigned port, unsigned device) { (void)port; (void)device; }
void retro_init(void) {}
void retro_deinit(void) {}
void retro_reset(void) { frame = 0; }
size_t retro_serialize_size(void) { return 0; }
bool retro_serialize(void *data, size_t len) { (void)data; (void)len; return false; }
bool retro_unserialize(const void *data, size_t len) { (void)data; (void)len; return false; }
void *retro_get_memory_data(unsigned id) { (void)id; return NULL; }
size_t retro_get_memory_size(unsigned id) { (void)id; return 0; }

bool retro_load_game(const struct game_info *content) {
    check(content->path && !content->data && !content->len, "expected path-only content");
    struct render unsupported = {.api = 6, .reset = reset_context};
    check(!env(14, &unsupported), "unknown graphics context was accepted");
    hw = (struct render){.api = 4, .reset = reset_context, .depth = true, .stencil = true,
        .bottom_left = true, .major = 3, .destroy = destroy_context};
    width = 80;
    height = 52;
    frame = 0;
    return env(14, &hw);
}

void retro_unload_game(void) {
    check(!get_string, "destroy must happen before the core unloads");
}

void retro_get_system_av_info(struct av_info *info) {
    *info = (struct av_info){{width, height, width, height, (float)width / (float)height}, {60, 48000}};
}

static void block(int x, int y, int w, int h, float r, float g, float b) {
    scissor(x, y, w, h);
    clear_color(r, g, b, 1);
    clear(COLOR);
}

void retro_run(void) {
    unsigned step = frame++;
    if (step % 2) {
        video(NULL, width, height, 0);
        return;
    }
    if (step == 60) {
        width *= 2;
        height *= 2;
        struct av_info info;
        retro_get_system_av_info(&info);
        check(env(32, &info), "resize was refused");
        printf("resize: %ux%u\n", width, height);
    }
    bind_framebuffer(FRAMEBUFFER, (unsigned)hw.framebuffer());
    disable(SCISSOR);
    clear_color(0.055f, 0.083f, 0.14f, 1);
    clear(COLOR | DEPTH | STENCIL);
    enable(SCISSOR);
    int unit = (int)width / 80;
    block(6*unit, 29*unit, 41*unit, 17*unit, 0.94f, 0.40f, 0.30f);
    block(52*unit, 29*unit, 22*unit, 17*unit, 0.39f, 0.78f, 0.84f);
    block(6*unit, 6*unit, 26*unit, 18*unit, 0.94f, 0.77f, 0.36f);
    block(37*unit, 6*unit, 37*unit, 18*unit, 0.46f, 0.68f, 0.52f);
    block(39*unit, 38*unit, 4*unit, 4*unit, 1, 1, 1);
    disable(SCISSOR);
    video((const void *)UINTPTR_MAX, width, height, 0);
}
