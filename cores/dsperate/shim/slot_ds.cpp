#include "slot_ds.h"
#include "drawing.h"

#include "core/cheat/database.h"
#include "core/host_cores.h"
#include "core/input/input_log.h"
#include "core/mem/bus.h"
#include "core/nds.h"
#include "core/state/state.h"
#include "blip_buf/blip_buf.h"
#if DSPERATE_JIT
#include "core/cpu/jit/jit.h"
#endif

#if defined(__linux__)
#include <dirent.h>
#include <sched.h>
#include <sys/syscall.h>
#include <unistd.h>
#endif

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <string>
#include <sys/stat.h>
#include <vector>

constexpr int SLOT_DS_BLIP_SIZE = 8192;
constexpr double SLOT_DS_OUTPUT_HZ = 48000.0;

struct slot_ds {
  ds::NDS nds;
  std::string rom;
  std::vector<uint32_t> screens = std::vector<uint32_t>(SLOT_DS_W * SLOT_DS_H, 0xFF000000u);
  std::vector<ds::u8> state;
  bool jit = false;
  bool gpu3d = false;
  blip_t* left = blip_new(SLOT_DS_BLIP_SIZE);
  blip_t* right = blip_new(SLOT_DS_BLIP_SIZE);
  ds::s16 last[2] = {0, 0};
  long emu_tid = 0;
  uint64_t frames = 0, placed_at = 0;
  int drawing = -1;
  ds::cheat::Code undo_drawing;
  int stick_code = -1;
  ds::s16 sticks[4] = {0, 0, 0, 0};
  ~slot_ds() {
    blip_delete(left);
    blip_delete(right);
  }
};

namespace {

bool exists(const std::string& path) {
  struct stat st;
  return stat(path.c_str(), &st) == 0 && S_ISREG(st.st_mode);
}

constexpr int SLOT_DS_CLOCKS = 512;
constexpr size_t SLOT_DS_CHUNK = 512;

void clear_audio(slot_ds* ds) {
  blip_clear(ds->left);
  blip_clear(ds->right);
  ds->last[0] = ds->last[1] = 0;
}

void feed_audio(slot_ds* ds) {
  const double clock = ds->nds.spu.output_rate_hz() * SLOT_DS_CLOCKS;
  blip_set_rates(ds->left, clock, SLOT_DS_OUTPUT_HZ);
  blip_set_rates(ds->right, clock, SLOT_DS_OUTPUT_HZ);
  ds::s16 raw[SLOT_DS_CHUNK * 2];
  size_t n;
  while ((n = ds->nds.spu.take(raw, SLOT_DS_CHUNK)) != 0) {
    if (blip_samples_avail(ds->left) > SLOT_DS_BLIP_SIZE - 2048) continue;
    unsigned t = 0;
    for (size_t i = 0; i < n; ++i) {
      t += SLOT_DS_CLOCKS;
      const int l = raw[i * 2], r = raw[i * 2 + 1];
      if (l != ds->last[0]) blip_add_delta(ds->left, t, l - ds->last[0]);
      if (r != ds->last[1]) blip_add_delta(ds->right, t, r - ds->last[1]);
      ds->last[0] = static_cast<ds::s16>(l);
      ds->last[1] = static_cast<ds::s16>(r);
    }
    blip_end_frame(ds->left, t);
    blip_end_frame(ds->right, t);
  }
}

bool boot(slot_ds* ds) {
  clear_audio(ds);
  ds->nds.reset();
  if (!ds->nds.load_rom(ds->rom)) return false;
  ds->nds.setup_direct_boot();
  ds->nds.io.start_rtc_clock();
#if DSPERATE_JIT
  if (!ds->jit) ds->jit = ds::jit::attach(ds->nds, true, true);
#endif
  if (ds->gpu3d) {
    std::string why;
    ds->nds.gpu3d.renderer().set_aa(false);
    if (!ds->nds.gpu3d.renderer().set_gpu(true, &why)) {
      std::fprintf(stderr, "slot_ds: gpu3d unavailable (%s), drawing on the CPU\n", why.c_str());
      ds->gpu3d = false;
    } else {
      std::fprintf(stderr, "slot_ds: gpu3d on\n");
    }
  }
  return true;
}

// One code for the game, still off: of those that aim with the second stick too, the first.
void find_stick_code(slot_ds* ds, const ds::u8* header) {
  ds::cheat::GameCheats analog, found;
  std::string err;
  if (!ds::cheat::load_analog_for_header("", header, analog, err) ||
      !ds::cheat::merge_analog(found, std::move(analog), ds::cheat::header_checksum(header))) {
    if (!err.empty()) std::fprintf(stderr, "slot_ds: stick code: %s\n", err.c_str());
    return;
  }
  for (size_t i = 0; i < found.codes.size(); ++i) {
    ds::cheat::Code& c = found.codes[i];
    c.enabled = false;
    if (c.analog && !c.is_note() && (ds->stick_code < 0 || (found.codes[ds->stick_code].analog_nub() && !c.analog_nub())))
      ds->stick_code = static_cast<int>(i);
  }
  ds->nds.cheats.codes = std::move(found.codes);
}

void find_codes(slot_ds* ds) {
  ds->stick_code = ds->drawing = -1;
  ds->undo_drawing = {};
  auto& cheats = ds->nds.cheats;
  cheats.codes.clear();
  cheats.forget_writes();
  if (!ds->nds.cart) return;
  ds::u8 header[512] = {};
  ds->nds.cart->rom_read(0, header, sizeof header);
  find_stick_code(ds, header);
  ds::cheat::Code apply;
  if (drawing_code(header, ds->nds.cart->source(), apply, ds->undo_drawing)) {
    ds->drawing = static_cast<int>(cheats.codes.size());
    cheats.codes.push_back(std::move(apply));
  }
}

void sync_drawing(slot_ds* ds) {
  if (ds->drawing < 0) return;
  auto& cheats = ds->nds.cheats;
  const auto& code = cheats.codes[ds->drawing];
  cheats.run_code(ds->nds, code.enabled ? code : ds->undo_drawing);
}

// The stick's up is negative, the codes take the 3DS's, where up is positive.
ds::s16 upwards(ds::s16 y) { return static_cast<ds::s16>(y == INT16_MIN ? INT16_MAX : -y); }

void unpin_all() {
#if defined(__linux__)
  cpu_set_t all;
  CPU_ZERO(&all);
  for (long c = 0, n = sysconf(_SC_NPROCESSORS_CONF); c < n && c < CPU_SETSIZE; ++c) CPU_SET(c, &all);
  DIR* d = opendir("/proc/self/task");
  if (!d) return;
  while (dirent* e = readdir(d))
    if (e->d_name[0] >= '0' && e->d_name[0] <= '9') sched_setaffinity(static_cast<pid_t>(std::atol(e->d_name)), sizeof all, &all);
  closedir(d);
#endif
}

void place_threads(slot_ds* ds) {
#if defined(__linux__)
  const long tid = static_cast<long>(syscall(SYS_gettid));
#else
  const long tid = 1;
#endif
  if (tid != ds->emu_tid) {
    ds->emu_tid = tid;
    ds->placed_at = ds->frames;
    ds::place_current_thread(ds::ThreadRole::Emu);
    ds::place_foreign_threads();
  } else if (ds->frames - ds->placed_at == 120) {
    ds::place_foreign_threads();
  }
}

void copy_screens(slot_ds* ds) {
  for (int s = 0; s < 2; ++s)
    std::memcpy(ds->screens.data() + s * SLOT_DS_W * 192, ds->nds.gpu.framebuffer(s), SLOT_DS_W * 192 * 4);
}

}

extern "C" {

uint32_t slot_ds_abi(void) { return SLOT_DS_ABI; }
double slot_ds_fps(void) { return 59.8261; }
double slot_ds_sample_rate(void) { return SLOT_DS_OUTPUT_HZ; }

slot_ds* slot_ds_open(const char* bios_dir) {
  ds::set_thread_layout(true);
  slot_ds* ds = new slot_ds;
  std::string dir = bios_dir ? bios_dir : "";
  std::string b9 = dir + "/bios9.bin", b7 = dir + "/bios7.bin", fw = dir + "/firmware.bin";
  const bool real = !dir.empty() && exists(b9) && exists(b7) && exists(fw);
  ds->gpu3d = !dir.empty() && exists(dir + "/../System/ds-gpu3d.on");
  std::string err;
  if (!ds->nds.load_bios(real ? b9 : "", real ? b7 : "", real ? fw : "", {}, &err)) {
    std::fprintf(stderr, "slot_ds: bios: %s\n", err.c_str());
    if (!real || !ds->nds.load_bios("", "", "", {}, &err)) {
      delete ds;
      return nullptr;
    }
  }
  return ds;
}

void slot_ds_set_language(slot_ds* ds, int language) {
  if (!ds->nds.firmware_synthetic || language < 1 || language > 5) return;
  ds::bios::UserSettings user;
  user.language = static_cast<ds::u8>(language);
  ds->nds.write_user_settings(ds::NDS::UserField::Language, user);
}

int slot_ds_load(slot_ds* ds, const char* rom) {
  ds->rom = rom ? rom : "";
  if (!boot(ds)) return 1;
  find_codes(ds);
  return 0;
}

void slot_ds_reset(slot_ds* ds) {
  std::vector<ds::u8> save;
  if (ds->nds.cart) save = ds->nds.cart->sram();
  if (boot(ds) && !save.empty()) ds->nds.cart->load_save(save.data(), save.size());
}

void slot_ds_run_frame(slot_ds* ds, uint16_t buttons, uint8_t touch_x, uint8_t touch_y, int touch_down, int lid_shut) {
  ds::input::Frame f;
  f.buttons = buttons;
  f.x = touch_x;
  f.y = touch_y;
  f.down = touch_down != 0;
  f.lid = lid_shut != 0;
  f.cpad_x = ds->sticks[0];
  f.cpad_y = upwards(ds->sticks[1]);
  f.cstick_x = ds->sticks[2];
  f.cstick_y = upwards(ds->sticks[3]);
  ds::input::apply(ds->nds, f);
  place_threads(ds);
  ++ds->frames;
  ds->nds.run_frame();
  copy_screens(ds);
}

void slot_ds_skip_draw(slot_ds* ds, int skip) { ds->nds.gpu.set_frame_skip(skip != 0); }

const uint32_t* slot_ds_screens(slot_ds* ds) { return ds->screens.data(); }

size_t slot_ds_take_audio(slot_ds* ds, int16_t* dst, size_t max_frames) {
  feed_audio(ds);
  const int want = static_cast<int>(max_frames < static_cast<size_t>(SLOT_DS_BLIP_SIZE) ? max_frames : SLOT_DS_BLIP_SIZE);
  const int got = blip_read_samples(ds->left, dst, want, 1);
  blip_read_samples(ds->right, dst + 1, got, 1);
  return static_cast<size_t>(got);
}

const uint8_t* slot_ds_ram(slot_ds* ds, int part, size_t* n) {
  ds::mem::Bus& bus = ds->nds.bus;
  switch (part) {
    case 0: *n = ds::mem::Bus::MAIN_RAM_SIZE; return bus.main_ram.get();
    case 1: *n = ds::mem::Bus::DTCM_SIZE; return bus.dtcm.get();
    default: *n = 0; return nullptr;
  }
}

int slot_ds_drawing_code(slot_ds* ds) {
  return ds->drawing >= 0;
}

void slot_ds_set_drawing_code(slot_ds* ds, int on) {
  if (ds->drawing < 0) return;
  auto& code = ds->nds.cheats.codes[ds->drawing];
  if (code.enabled == (on != 0)) return;
  code.enabled = on != 0;
  sync_drawing(ds);
}

int slot_ds_stick_code(slot_ds* ds) {
  if (ds->stick_code < 0) return 0;
  return ds->nds.cheats.codes[ds->stick_code].analog_nub() ? 2 : 1;
}

void slot_ds_set_stick_code(slot_ds* ds, int on) {
  if (ds->stick_code < 0) return;
  ds::cheat::Code& code = ds->nds.cheats.codes[ds->stick_code];
  if (code.enabled == (on != 0)) return;
  code.enabled = on != 0;
  const ds::cheat::AnalogRequest want = ds::cheat::analog_request(ds->nds.cheats.codes);
  ds::input::clear_analog(ds->nds);
  ds->nds.analog_patch = want.schemes > 0;
  ds->nds.analog_full = want.nub;
  ds->nds.analog_layout = want.extended ? ds::NDS::AnalogLayout::Extended : ds::NDS::AnalogLayout::Packed;
}

void slot_ds_set_sticks(slot_ds* ds, int16_t lx, int16_t ly, int16_t rx, int16_t ry) {
  const ds::s16 now[4] = {lx, ly, rx, ry};
  std::memcpy(ds->sticks, now, sizeof now);
}

size_t slot_ds_save_size(slot_ds* ds) { return ds->nds.cart ? ds->nds.cart->sram().size() : 0; }

size_t slot_ds_save_read(slot_ds* ds, uint8_t* dst, size_t n) {
  if (!ds->nds.cart) return 0;
  const std::vector<ds::u8>& s = ds->nds.cart->sram();
  const size_t k = n < s.size() ? n : s.size();
  std::memcpy(dst, s.data(), k);
  ds->nds.cart->clear_sram_dirty();
  return k;
}

int slot_ds_save_write(slot_ds* ds, const uint8_t* src, size_t n) {
  if (!ds->nds.cart) return 1;
  ds->nds.cart->load_save(src, n);
  return 0;
}

int slot_ds_save_dirty(slot_ds* ds) { return ds->nds.cart && ds->nds.cart->sram_dirty() ? 1 : 0; }

size_t slot_ds_state_save(slot_ds* ds, const uint8_t** out) {
  ds::state::Writer w;
  std::string err;
  if (!ds->nds.save_state(w, err)) {
    std::fprintf(stderr, "slot_ds: save state: %s\n", err.c_str());
    *out = nullptr;
    return 0;
  }
  ds->state = std::move(w.data());
  *out = ds->state.data();
  return ds->state.size();
}

int slot_ds_state_load(slot_ds* ds, const uint8_t* src, size_t n) {
  std::vector<ds::u8> save;
  if (ds->nds.cart) save = ds->nds.cart->sram();
  ds::state::Reader r(src, n);
  std::string err;
  if (ds->nds.load_state(r, err)) {
    sync_drawing(ds);
    clear_audio(ds);
    copy_screens(ds);
    return 0;
  }
  std::fprintf(stderr, "slot_ds: load state: %s\n", err.c_str());
  if (boot(ds) && !save.empty()) ds->nds.cart->load_save(save.data(), save.size());
  return 1;
}

void slot_ds_close(slot_ds* ds) {
#if DSPERATE_JIT
  if (ds->jit) ds::jit::detach(ds->nds);
#endif
  delete ds;
  ds::set_thread_layout(false);
  unpin_all();
}

}

// zig links a shared library without crtbeginS.o, which is what runs its static destructors on
// dlclose. Without this they run when slot exits, in a library no longer there, and crash it.
extern "C" void __cxa_finalize(void*);
extern "C" __attribute__((visibility("hidden"))) void* __dso_handle;
__attribute__((destructor)) static void slot_ds_unload() { __cxa_finalize(&__dso_handle); }
