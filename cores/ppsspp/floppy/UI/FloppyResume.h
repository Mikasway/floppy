#pragma once

#include <string_view>

#include "Common/File/Path.h"

// Eject leaves a state of its own, which the next launch loads once.
bool FloppyResumeStateEnabled();
Path FloppyResumeStatePath(std::string_view gamePrefix);
bool FloppyResumeStateUsable(const Path &state);
// Whether the state PPSSPP says it wrote is whole on the card: a full one can cut its end.
bool FloppyResumeStateWritten(const Path &state);

// Eject asked nothing, then its state could not be written: the menu comes back with the question.
extern bool g_floppyStateRefused;
