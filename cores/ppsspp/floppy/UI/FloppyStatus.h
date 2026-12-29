#pragma once

#include <ctime>
#include <string>

#include "UI/FloppyCanvas.h"

// What Floppy's settings say of its menus, handed over by psp.sh in the environment.
struct FloppyLook {
	bool light = false;
	bool clock24h = true;
	bool batteryIcon = true;
	bool batteryPercent = true;

	static const FloppyLook &Get();
};

bool FloppyFrench();
std::string FloppyTime(const tm &time);
// Floppy's short date, "28 DÉC 18:02" or "DEC 28 18:02".
std::string FloppyDate(time_t when);

// The battery and the clock in the corners.
class FloppyStatus {
public:
	void Draw(FloppyCanvas &canvas);
	bool Charging() const { return charging_; }

private:
	void ReadBattery();

	double nextRead_ = 0.0;
	int percent_ = -1;
	bool charging_ = false;
};
