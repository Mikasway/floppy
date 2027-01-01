#include "drawing.h"
#include "core/cheat/database.h"
#include <cstring>

namespace {
struct Site {
  ds::u32 address, original, replacement;
};

// Dawn of Sorrow (Europe). Seal logic, practice demo and signature transitions
// identified from LagoLunatic's DSVEdit, located independently in the EU build.
constexpr Site dawn[] = {
    {0x02216684, 0xE5D00A76, 0xE3A00001},
    {0x021F4678, 0xE3A01002, 0xE3A01000},
    {0x02046248, 0xEBFFED18, 0xE1A00000},
    {0x0204625C, 0x13A00003, 0x13A00006},
};

// The EU header fixes the ARM9, overlay table and FAT ranges. Check the
// mapping of overlay 0 (file 0) too, before trusting its two instruction sites.
// Use the original secure area, before Cart re-encrypts it.
bool original_dawn(const ds::cart::RomSource& rom) {
  std::vector<ds::u8> bytes;
  auto matches = [&](ds::u32 offset, ds::u32 size, ds::u32 crc) {
    if (offset > rom.size() || size > rom.size() - offset) return false;
    bytes.resize(size);
    return rom.read_unpatched(offset, bytes.data(), size) == size &&
           ~ds::cheat::header_checksum(bytes.data(), size) == crc;
  };
  return matches(0xCD600, 32, 0xACA095B5) &&    // overlay 0 descriptor
         matches(0x449400, 8, 0xDED38488) &&    // FAT entry 0
         matches(0x4000, 0xC9478, 0x8D2DFD05) && // ARM9
         matches(0xCDC00, 0x7D9A0, 0x621C2FC9); // overlay 0
}

// AR: if the whole instruction matches, write one word, end if.
// An overlay may have replaced it since the last frame.
void guarded(ds::cheat::Code& code, ds::u32 addr, ds::u32 before, ds::u32 after) {
  code.words.insert(code.words.end(), {0x50000000 | addr, before, addr, after, 0xD0000000, 0});
}
} // namespace

bool drawing_code(const ds::u8* header, const ds::cart::RomSource& rom,
                  ds::cheat::Code& apply, ds::cheat::Code& undo) {
  if (std::memcmp(header + 12, "ACVP", 4) || ds::cheat::header_checksum(header) != 0x6101BD47 ||
      !original_dawn(rom)) return false;
  for (const auto& s : dawn) {
    guarded(apply, s.address, s.original, s.replacement);
    guarded(undo, s.address, s.replacement, s.original);
  }
  return true;
}
