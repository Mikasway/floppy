#pragma once

#include <cstdint>
#include <string_view>

// Floppy's three bitmap faces, capitals only: a small letter draws its capital.

struct FloppyRun {
	int8_t x, y;  // From the capitals' top left: an accent is above 0.
	uint8_t w;
};

struct FloppyGlyph {
	uint16_t ch;
	uint8_t advance;
	uint16_t first;
	uint8_t count;
};

struct FloppyFace {
	int cap;  // The capitals' height.
	int gap;  // Between two letters.
	const FloppyRun *runs;
	const FloppyGlyph *glyphs;
	int count;

	const FloppyGlyph *Find(uint32_t ch) const;  // nullptr: not in the face.
	const FloppyGlyph &Glyph(uint32_t ch) const;  // A question mark stands in.
	int Width(std::string_view line) const;
};

// Every letter is drawn on squares of this many screen pixels.
constexpr int FLOPPY_DOT = 2;

extern const FloppyFace &kFloppySmall;
extern const FloppyFace &kFloppyTitle;
extern const FloppyFace &kFloppyTall;

// A shaded letter's eight colours, top to bottom.
extern const uint32_t *const kFloppyWhite;
extern const uint32_t *const kFloppyDim;
extern const uint32_t *const kFloppyGold;
