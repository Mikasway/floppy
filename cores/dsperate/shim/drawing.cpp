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

constexpr struct {
  char id[5];
  ds::u32 checksum;
  const Site* sites;
  size_t count;
} games[] = {{"ACVP", 0x6101BD47, dawn, sizeof dawn / sizeof *dawn}};

// AR: if the whole instruction matches, write one word, end if.
// An overlay may have replaced it since the last frame.
void guarded(ds::cheat::Code& code, ds::u32 addr, ds::u32 before, ds::u32 after) {
  code.words.insert(code.words.end(), {0x50000000 | addr, before, addr, after, 0xD0000000, 0});
}
} // namespace

bool drawing_code(const ds::u8* header, ds::cheat::Code& apply, ds::cheat::Code& undo) {
  for (const auto& game : games) {
    if (std::memcmp(header + 12, game.id, 4) || ds::cheat::header_checksum(header) != game.checksum) continue;
    for (size_t i = 0; i < game.count; ++i) {
      const auto& s = game.sites[i];
      guarded(apply, s.address, s.original, s.replacement);
      guarded(undo, s.address, s.replacement, s.original);
    }
    return true;
  }
  return false;
}
