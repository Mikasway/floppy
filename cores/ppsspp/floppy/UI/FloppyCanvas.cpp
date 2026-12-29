#include <vector>

#include "Common/Data/Encoding/Utf8.h"
#include "Common/Render/DrawBuffer.h"
#include "Common/System/Display.h"
#include "UI/FloppyCanvas.h"

constexpr uint32_t BLACK = 0xFF000000;
constexpr uint32_t DIM = 0xFFA49A9A;
constexpr uint32_t ON_LIGHT = 0xFF3A3A36;
// The draw buffer holds ten thousand rectangles and does not check.
constexpr int MAX_RECTS = 8000;

// The colour of a dot's row in a shaded face: eight shades spread over its rows.
static uint32_t Shade(const uint32_t *shades, int row, int rows) {
	row = row < 0 ? 0 : row >= rows ? rows - 1 : row;
	return shades[(row * 7 + (rows - 1) / 2) / (rows - 1)];
}

FloppyCanvas::FloppyCanvas(UIContext &dc)
	: dc_(dc), width_(g_display.pixel_xres), height_(g_display.pixel_yres) {}

void FloppyCanvas::Begin() {
	dc_.Flush();
	dc_.BeginNoTex();
	rects_ = 0;
}

void FloppyCanvas::End() {
	dc_.Flush();
	dc_.Begin();
}

void FloppyCanvas::Rect(int x, int y, int w, int h, uint32_t color) {
	if (++rects_ == MAX_RECTS) {
		dc_.Flush();
		dc_.BeginNoTex();
		rects_ = 0;
	}
	const float sx = g_display.dpi_scale_x, sy = g_display.dpi_scale_y;
	dc_.Draw()->Rect(x * sx, y * sy, w * sx, h * sy, color);
}

void FloppyCanvas::CutRect(int x, int y, int w, int h, uint32_t color) {
	Rect(x + 2, y, w - 4, h, color);
	Rect(x, y + 2, 2, h - 4, color);
	Rect(x + w - 2, y + 2, 2, h - 4, color);
}

int FloppyCanvas::TextWidth(const FloppyFace &face, std::string_view text) {
	return text.empty() ? 0 : (face.Width(text) + 1) * FLOPPY_DOT;
}

void FloppyCanvas::Text(const FloppyFace &face, std::string_view text, int x, int y, Ink ink) {
	if (ink == Ink::Hollow) {
		Hollow(face, text, x, y);
		return;
	}
	const uint32_t *shades = ink == Ink::Gold ? kFloppyGold : ink == Ink::Dim ? kFloppyDim : kFloppyWhite;
	const uint32_t flat = ink == Ink::OnLight ? ON_LIGHT : ink == Ink::Dim ? DIM : 0xFFFFFFFF;
	const bool shaded = &face != &kFloppySmall && ink != Ink::OnLight;
	// The shadow of the whole line first: a letter covers its neighbour's.
	for (int pass = ink == Ink::OnLight ? 1 : 0; pass < 2; pass++) {
		const int drop = pass == 0 ? FLOPPY_DOT : 0;
		int pen = x + drop;
		UTF8 utf(text);
		while (!utf.end()) {
			const FloppyGlyph &glyph = face.Glyph(utf.next());
			for (int i = 0; i < glyph.count; i++) {
				const FloppyRun &run = face.runs[glyph.first + i];
				const uint32_t color = pass == 0 ? BLACK : shaded ? Shade(shades, run.y, face.cap) : flat;
				Rect(pen + run.x * FLOPPY_DOT, y + drop + run.y * FLOPPY_DOT, run.w * FLOPPY_DOT, FLOPPY_DOT, color);
			}
			pen += (glyph.advance + face.gap) * FLOPPY_DOT;
		}
	}
}

// A row that cannot be used: the outline of its letters, one screen pixel thick.
void FloppyCanvas::Hollow(const FloppyFace &face, std::string_view text, int x, int y) {
	const int margin = 5 * FLOPPY_DOT;
	const int w = TextWidth(face, text) + 2 * margin, h = face.cap * FLOPPY_DOT + 2 * margin;
	std::vector<uint8_t> ink((size_t)w * h);
	int pen = margin;
	UTF8 utf(text);
	while (!utf.end()) {
		const FloppyGlyph &glyph = face.Glyph(utf.next());
		for (int i = 0; i < glyph.count; i++) {
			const FloppyRun &run = face.runs[glyph.first + i];
			for (int py = 0; py < FLOPPY_DOT; py++) {
				for (int px = 0; px < run.w * FLOPPY_DOT; px++)
					ink[(size_t)(margin + run.y * FLOPPY_DOT + py) * w + pen + run.x * FLOPPY_DOT + px] = 1;
			}
		}
		pen += (glyph.advance + face.gap) * FLOPPY_DOT;
	}
	auto edge = [&](int px, int py) {
		if (!ink[(size_t)py * w + px])
			return false;
		for (int dy = -1; dy <= 1; dy++) {
			for (int dx = -1; dx <= 1; dx++) {
				if (!ink[(size_t)(py + dy) * w + px + dx])
					return true;
			}
		}
		return false;
	};
	for (int py = 1; py < h - 1; py++) {
		for (int px = 1; px < w - 1; px++) {
			int end = px;
			while (end < w - 1 && edge(end, py))
				end++;
			if (end > px)
				Rect(x - margin + px, y - margin + py, end - px, 1, DIM);
			px = end;
		}
	}
}

void FloppyCanvas::Pointer(int x, int y, int rows) {
	for (int pass = 0; pass < 2; pass++) {
		const int drop = pass == 0 ? FLOPPY_DOT : 0;
		for (int row = 0; row < rows; row++) {
			const int dots = 1 + (row < rows - 1 - row ? row : rows - 1 - row);
			Rect(x + drop, y + drop + row * FLOPPY_DOT, dots * FLOPPY_DOT, FLOPPY_DOT, pass == 0 ? BLACK : Shade(kFloppyGold, row, rows));
		}
	}
}

void FloppyCanvas::Image(Draw::Texture *texture, int x, int y, int w, int h, float u1, float v1, float u2, float v2) {
	const float sx = g_display.dpi_scale_x, sy = g_display.dpi_scale_y;
	dc_.Flush();
	dc_.GetDrawContext()->BindTexture(0, texture);
	dc_.Draw()->DrawTexRect(x * sx, y * sy, (x + w) * sx, (y + h) * sy, u1, v1, u2, v2, 0xFFFFFFFF);
	dc_.Flush();
	dc_.RebindTexture();
}
