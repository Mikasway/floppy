#pragma once

#include <cstdint>
#include <string_view>

#include "Common/UI/Context.h"
#include "Common/Render/Text/FloppyFont.h"

// Draws Floppy's rectangles and letters on whole screen pixels, whatever PPSSPP's UI scale is.
class FloppyCanvas {
public:
	enum class Ink { White, Dim, Gold, Hollow, OnLight };

	// Rectangles and letters go between Begin and End.
	explicit FloppyCanvas(UIContext &dc);
	void Begin();
	void End();

	int Width() const { return width_; }
	int Height() const { return height_; }

	void Rect(int x, int y, int w, int h, uint32_t color);
	// A corner is two pixels short on each side.
	void CutRect(int x, int y, int w, int h, uint32_t color);
	// x, y: the capitals' top left.
	void Text(const FloppyFace &face, std::string_view text, int x, int y, Ink ink);
	// The arrow beside a chosen row, as tall as `rows` dots.
	void Pointer(int x, int y, int rows);
	// A part of a texture, outside Begin and End.
	void Image(Draw::Texture *texture, int x, int y, int w, int h, float u1 = 0.0f, float v1 = 0.0f, float u2 = 1.0f, float v2 = 1.0f);

	// On screen, shadow included.
	static int TextWidth(const FloppyFace &face, std::string_view text);

private:
	void Hollow(const FloppyFace &face, std::string_view text, int x, int y);

	UIContext &dc_;
	int width_;
	int height_;
	int rects_ = 0;
};
