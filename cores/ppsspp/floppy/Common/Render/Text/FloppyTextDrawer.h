#pragma once

#include "Common/Render/Text/draw_text.h"

// PPSSPP's own pages in Floppy's letters, always on whole pixels: a text asked smaller takes a
// smaller face, never a stretched one.
class FloppyTextDrawer : public TextDrawer {
public:
	explicit FloppyTextDrawer(Draw::DrawContext *draw) : TextDrawer(draw) {}

	// A text with a letter Floppy does not draw (a Japanese title) stays in PPSSPP's own.
	static bool Covers(std::string_view str);

	void SetOrCreateFont(const FontStyle &style) override;
	void SetFontScale(float xscale, float yscale) override;
	bool DrawStringBitmap(std::vector<uint8_t> &bitmapData, TextStringEntry &entry, Draw::DataFormat texFormat, std::string_view str, int align, bool fullColor) override;

protected:
	void MeasureStringInternal(std::string_view str, float *w, float *h) override;
	bool SupportsColorEmoji() const override { return false; }
	void ClearFonts() override {}

private:
	void PickFace();

	int askedPts_ = 0;
	float askedScale_ = 1.0f;
};
