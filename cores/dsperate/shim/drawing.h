#pragma once
#include "core/cart/rom_source.h"
#include "core/cheat/ar_engine.h"

bool drawing_code(const ds::u8* header, const ds::cart::RomSource& rom,
                  ds::cheat::Code& apply, ds::cheat::Code& undo);
