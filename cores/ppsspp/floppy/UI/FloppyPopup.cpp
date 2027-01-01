#include <algorithm>
#include <cmath>

#include "Common/Data/Encoding/Utf8.h"
#include "Common/Data/Text/I18n.h"
#include "Common/StringUtils.h"
#include "Common/TimeUtil.h"
#include "Common/UI/IconCache.h"
#include "Core/FloppyAchievements.h"
#include "Core/RetroAchievements.h"
#include "UI/FloppyCanvas.h"
#include "UI/FloppyPopup.h"
#include "UI/FloppyStatus.h"

// In dots of two screen pixels, as slot-ui has them.
constexpr int PLATE_W = 236, PLATE_H = 42;
constexpr int WELL_X = 7, WELL_Y = 6, WELL_W = 34, WELL_H = 29;
constexpr int WORDS_X = 52, PAD = 12;
constexpr int CUP_W = 9, CUP_H = 8, CUP_DOT = 3;
// In screen pixels.
constexpr int BADGE = 56, EDGE_Y = 10;

constexpr uint32_t BLACK = 0xFF000000, SHADOW = 0xFF0E0408;
constexpr uint32_t CUP_LIT = 0xFF3FD2FF, CUP_SHADE = 0xFF0096D8;

struct Stuff {
	uint32_t face, trim, light, shade;
	uint32_t ink[3], relief;
	uint32_t ring, floor, foot, top;
};
constexpr Stuff LIGHT = {
	0xFFAAAAA8, 0xFFBEBEBC, 0xFFCCCCC9, 0xFF8A8886,
	{ 0xFF423C3C, 0xFF2B2727, 0xFF1E1B1B }, 0xFFDADAD8,
	0xFFDADAD8, 0xFF2B2727, 0xFF5B5353, 0xFF161414,
};
constexpr Stuff DARK = {
	0xFF292424, 0xFF574D4D, 0xFF797671, 0xFF1C1818,
	{ 0xFFFFFFFF, 0xFFDADAD8, 0xFFAAAAA8 }, 0xFF0A0808,
	0xFF797671, 0xFF121010, 0xFF423C3C, 0xFF070606,
};

// The plate's dots, from its black line's corner.
struct Dots {
	FloppyCanvas &canvas;
	int x, y;
	void Rect(int dx, int dy, int w, int h, uint32_t color) const { canvas.Rect(x + 2 * dx, y + 2 * dy, 2 * w, 2 * h, color); }
	void Round(int dx, int dy, int w, int h, uint32_t color) const {
		Rect(dx + 1, dy, w - 2, h, color);
		Rect(dx, dy + 1, w, h - 2, color);
	}
	void Round2(int dx, int dy, int w, int h, uint32_t color) const {
		Rect(dx + 2, dy, w - 4, h, color);
		Rect(dx + 1, dy + 1, w - 2, h - 2, color);
		Rect(dx, dy + 2, w, h - 4, color);
	}
	// Letters standing out of the plate. dx, dy: the capitals' top left.
	void Letters(const FloppyFace &face, std::string_view text, int dx, int dy, const Stuff &s) const {
		for (int relief = 1; relief >= 0; relief--) {
			int pen = dx;
			UTF8 utf(text);
			while (!utf.end()) {
				const FloppyGlyph &glyph = face.Glyph(utf.next());
				for (int i = 0; i < glyph.count; i++) {
					const FloppyRun &run = face.runs[glyph.first + i];
					const uint32_t ink = relief ? s.relief : s.ink[std::clamp((int)run.y, 0, face.cap - 1) * 3 / face.cap];
					Rect(pen + run.x, dy + run.y + relief, run.w, 1, ink);
				}
				pen += glyph.advance + face.gap;
			}
		}
	}
};

// `text`, or as many of its letters as fit with an ellipsis.
static std::string Cut(const FloppyFace &face, const std::string &text, int room) {
	if (face.Width(text) <= room)
		return text;
	for (size_t end = text.size(); end-- > 0;) {
		if ((text[end] & 0xC0) == 0x80)
			continue;
		const std::string cut = std::string(StripSpaces(std::string_view(text).substr(0, end))) + "…";
		if (face.Width(cut) <= room)
			return cut;
	}
	return "";
}

void DrawFloppyPopup(UIContext &dc) {
	FloppyAchievements::Popup popup;
	float in = 0.0f;
	if (!FloppyAchievements::Shown(time_now_d(), &popup, &in))
		return;
	auto ac = GetI18NCategory(I18NCat::ACHIEVEMENTS);
	const std::string points = popup.completed ? "" : StringFromFormat("+%d", popup.number);
	std::string head = popup.completed ? popup.title : std::string(ac->T("Floppy Achievement", "Achievement!"));
	std::string line = popup.completed ? ApplySafeSubstitutions(ac->T("Floppy All Unlocked", "All %1 achievements unlocked"), popup.number) : popup.title;

	FloppyCanvas canvas(dc);
	const int pointsW = kFloppyTall.Width(points);
	const int beside = points.empty() ? WORDS_X + PAD : WORDS_X + pointsW + 2 * PAD;
	const int room = (canvas.Width() - 40) / 2 - 2 - beside;
	const FloppyFace &face = kFloppyTitle.Width(line) <= room ? kFloppyTitle : kFloppySmall;
	head = Cut(kFloppyTall, head, room);
	line = Cut(face, line, room);
	const int w = std::max(PLATE_W, (beside + std::max(kFloppyTall.Width(head), face.Width(line)) + 1) & ~1);
	const int pixelH = 2 * (PLATE_H + 5);
	const int x = (canvas.Width() - 2 * (w + 2)) / 2;
	const int y = (int)lroundf(-pixelH + (EDGE_Y + pixelH) * in);

	const Stuff &s = FloppyLook::Get().light ? LIGHT : DARK;
	const Dots dots{ canvas, x, y };
	Achievements::DownloadImageIfMissing(popup.badge);
	Draw::Texture *badge = g_iconCache.BindIconTexture(&dc, popup.badge);
	canvas.Begin();
	dots.Rect(5, 1 + PLATE_H, w - 4, 4, SHADOW);
	dots.Round2(0, 0, w + 2, PLATE_H + 2, BLACK);
	dots.Round(1, 1, w, PLATE_H, s.face);
	dots.Rect(2, 1, w - 2, 1, s.light);
	dots.Rect(2, 2, w - 2, 1, s.trim);
	dots.Rect(1, 2, 1, PLATE_H - 3, s.light);
	dots.Rect(w, 2, 1, PLATE_H - 3, s.shade);
	dots.Rect(2, PLATE_H - 1, w - 2, 1, s.trim);
	dots.Rect(2, PLATE_H, w - 2, 1, s.shade);
	const int wx = 1 + WELL_X, wy = 1 + WELL_Y;
	dots.Round2(wx - 2, wy - 2, WELL_W + 4, WELL_H + 4, s.ring);
	dots.Round2(wx - 1, wy - 1, WELL_W + 2, WELL_H + 2, BLACK);
	dots.Round(wx, wy, WELL_W, WELL_H, s.floor);
	dots.Rect(wx + 1, wy, WELL_W - 2, 2, s.top);
	dots.Rect(wx + 1, wy + WELL_H - 1, WELL_W - 2, 1, s.foot);
	if (!badge) {
		static const char *const cup[CUP_H] = { "#.#####.#", "#.#####.#", "#.#####.#", ".#######.", "..#####..", "...###...", "....#....", "..#####.." };
		const int cx = wx + (WELL_W - CUP_W * CUP_DOT + 1) / 2, cy = wy + (WELL_H - CUP_H * CUP_DOT + 1) / 2;
		for (int j = 0; j < CUP_H; j++) {
			for (int i = 0; i < CUP_W; i++) {
				if (cup[j][i] == '#')
					dots.Rect(cx + i * CUP_DOT, cy + j * CUP_DOT, CUP_DOT, CUP_DOT, i < 6 ? CUP_LIT : CUP_SHADE);
			}
		}
	}
	dots.Letters(kFloppyTall, head, 1 + WORDS_X, 10, s);
	dots.Letters(face, line, 1 + WORDS_X, 26, s);
	dots.Letters(kFloppyTall, points, 1 + w - PAD - pointsW, 16, s);
	canvas.End();
	if (badge)
		canvas.Image(badge, x + 2 * wx + (2 * WELL_W - BADGE) / 2, y + 2 * wy + (2 * WELL_H - BADGE) / 2, BADGE, BADGE);
}
