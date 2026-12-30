#include <algorithm>

#include "Common/Data/Encoding/Utf8.h"
#include "Common/Data/Text/Parsers.h"
#include "Common/StringUtils.h"
#include "Common/Render/Text/FloppyFont.h"
#include "Common/Render/Text/FloppyTextDrawer.h"

// Over and under the capitals, in dots: room for an accent, and as much below to stay centred.
static int Air(const FloppyFace &face) {
	return &face == &kFloppyTall ? 4 : 3;
}

static int LineHeight(const FloppyFace &face) {
	return (face.cap + 2 * Air(face)) * FLOPPY_DOT;
}

// The face for a font size. PickFace leaves only these three sizes in fontStyle_.
static const FloppyFace &FaceFor(float pts) {
	return pts < 19.0f ? kFloppySmall : pts < 25.0f ? kFloppyTitle : kFloppyTall;
}

static int LineWidth(const FloppyFace &face, std::string_view line) {
	return face.Width(line) * FLOPPY_DOT;
}

bool FloppyTextDrawer::Covers(std::string_view str) {
	UTF8 utf(str);
	while (!utf.end()) {
		const uint32_t ch = utf.next();
		if (ch != '\n' && ch != '\r' && !kFloppySmall.Find(ch))
			return false;
	}
	return true;
}

void FloppyTextDrawer::PickFace() {
	const FloppyFace &face = FaceFor(askedPts_ * askedScale_);
	const int pts = &face == &kFloppySmall ? 14 : &face == &kFloppyTitle ? 22 : 28;
	fontStyle_ = FontStyle(FontFamily::SansSerif, pts, FontStyleFlags::Default);
}

void FloppyTextDrawer::SetOrCreateFont(const FontStyle &style) {
	askedPts_ = style.sizePts;
	PickFace();
}

void FloppyTextDrawer::SetFontScale(float xscale, float yscale) {
	askedScale_ = std::min(xscale, yscale);
	PickFace();
}

void FloppyTextDrawer::MeasureStringInternal(std::string_view str, float *w, float *h) {
	const FloppyFace &face = FaceFor(fontStyle_.sizePts);
	std::vector<std::string_view> lines;
	SplitString(str, '\n', lines);
	int width = 0;
	for (std::string_view line : lines)
		width = std::max(width, LineWidth(face, line));
	*w = (float)width;
	*h = (float)(LineHeight(face) * (int)lines.size());
}

bool FloppyTextDrawer::DrawStringBitmap(std::vector<uint8_t> &bitmapData, TextStringEntry &entry, Draw::DataFormat texFormat, std::string_view str, int align, bool fullColor) {
	const FloppyFace &face = FaceFor(fontStyle_.sizePts);
	float w, h;
	MeasureStringInternal(str, &w, &h);
	if (w <= 0.0f || h <= 0.0f)
		return false;

	entry.texture = nullptr;
	entry.width = (int)w;
	entry.height = (int)h;
	entry.bmWidth = (entry.width + 3) & ~3;
	entry.bmHeight = entry.height;
	entry.lastUsedFrame = frameCount_;

	const size_t pixels = (size_t)entry.bmWidth * entry.bmHeight;
	// White at full strength or nothing: every byte of a lit pixel is 0xFF in all the formats.
	const size_t bytes = texFormat == Draw::DataFormat::R8_UNORM ? 1 : texFormat == Draw::DataFormat::R8G8B8A8_UNORM ? 4 : 2;
	bitmapData.assign(pixels * bytes, 0);

	std::vector<std::string_view> lines;
	SplitString(str, '\n', lines);
	int top = Air(face) * FLOPPY_DOT;
	for (std::string_view line : lines) {
		const int room = entry.width - LineWidth(face, line);
		int pen = (align & ALIGN_HCENTER) ? room / 2 : (align & ALIGN_RIGHT) ? room : 0;
		UTF8 utf(line);
		while (!utf.end()) {
			const FloppyGlyph &glyph = face.Glyph(utf.next());
			for (int i = 0; i < glyph.count; i++) {
				const FloppyRun &run = face.runs[glyph.first + i];
				const int x0 = std::max(0, pen + run.x * FLOPPY_DOT);
				const int x1 = std::min(entry.width, pen + (run.x + run.w) * FLOPPY_DOT);
				for (int y = top + run.y * FLOPPY_DOT; y < top + (run.y + 1) * FLOPPY_DOT; y++) {
					if (y >= 0 && y < entry.height && x0 < x1)
						std::fill_n(bitmapData.begin() + ((size_t)y * entry.bmWidth + x0) * bytes, (x1 - x0) * bytes, 0xFF);
				}
			}
			pen += (glyph.advance + face.gap) * FLOPPY_DOT;
		}
		top += LineHeight(face);
	}
	return true;
}
