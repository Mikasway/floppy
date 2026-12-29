#pragma once

#include <string_view>

#include "Common/File/Path.h"

// Eject leaves a state of its own, which the next launch loads once.
bool FloppyResumeStateEnabled();
Path FloppyResumeStatePath(std::string_view gamePrefix);
bool FloppyResumeStateUsable(const Path &state);
