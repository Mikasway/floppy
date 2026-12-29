#pragma once

#include "Common/Input/InputState.h"

// MENU held for a second ejects the game, as in the games Floppy plays itself.
void FloppyHoldKey(const KeyInput &key);
// Asked at every frame of the menu. True once per press, a second after MENU went down with no other button since.
bool FloppyMenuHeld();
