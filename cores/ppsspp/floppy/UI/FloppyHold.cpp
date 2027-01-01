#include <atomic>

#include "Common/TimeUtil.h"
#include "UI/FloppyHold.h"

// `MENU_HOLD_MS` in crates/slot-input/src/gesture.rs.
constexpr double HOLD_S = 1.0;
// Frames shown meanwhile. SDL's thread reads the buttons between two of them: after one long freeze,
// a short press would still look held, its release not read yet.
constexpr int HOLD_FRAMES = 10;

// Buttons come from SDL's thread. 0 when MENU is up, or its press is used up.
static std::atomic<double> g_menuDownAt{0.0};
static std::atomic<int> g_frames{0};

void FloppyHoldKey(const KeyInput &key) {
	if (key.flags & KeyInputFlags::CHAR)
		return;
	const bool menu = key.keyCode == NKCODE_BACK;
	if (key.flags & KeyInputFlags::DOWN) {
		if (!(key.flags & KeyInputFlags::IS_REPEAT)) {
			g_frames = 0;
			g_menuDownAt = menu ? time_now_d() : 0.0;
		}
	} else if (menu && (key.flags & KeyInputFlags::UP)) {
		g_menuDownAt = 0.0;
	}
}

bool FloppyMenuHeld() {
	double at = g_menuDownAt;
	// Not if the button moved meanwhile.
	return at > 0.0 && ++g_frames >= HOLD_FRAMES && time_now_d() - at >= HOLD_S && g_menuDownAt.compare_exchange_strong(at, 0.0);
}
