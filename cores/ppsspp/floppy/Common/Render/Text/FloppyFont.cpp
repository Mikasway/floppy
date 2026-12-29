#include <algorithm>

#include "Common/CommonFuncs.h"
#include "Common/Data/Encoding/Utf8.h"
#include "Common/Render/Text/FloppyFont.h"

#include "Common/Render/Text/FloppyFont.inc"

const FloppyFace &kFloppySmall = kSmall;
const FloppyFace &kFloppyTitle = kTitle;
const FloppyFace &kFloppyTall = kTall;
const uint32_t *const kFloppyWhite = kWhite;
const uint32_t *const kFloppyDim = kDim;
const uint32_t *const kFloppyGold = kGold;

const FloppyGlyph *FloppyFace::Find(uint32_t ch) const {
	const FloppyGlyph *end = glyphs + count;
	const FloppyGlyph *found = std::lower_bound(glyphs, end, ch, [](const FloppyGlyph &g, uint32_t c) { return g.ch < c; });
	return found != end && found->ch == ch ? found : nullptr;
}

const FloppyGlyph &FloppyFace::Glyph(uint32_t ch) const {
	const FloppyGlyph *found = Find(ch);
	return found ? *found : *Find('?');
}

int FloppyFace::Width(std::string_view line) const {
	int width = 0;
	UTF8 utf(line);
	while (!utf.end())
		width += Glyph(utf.next()).advance + gap;
	return std::max(0, width - gap);
}
