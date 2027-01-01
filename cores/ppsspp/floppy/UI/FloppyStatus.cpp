#include <algorithm>
#include <cstdlib>
#include <vector>

#include "Common/File/DirListing.h"
#include "Common/File/FileUtil.h"
#include "Common/StringUtils.h"
#include "Common/TimeUtil.h"
#include "Core/Config.h"
#include "UI/FloppyStatus.h"

constexpr uint32_t HUD_INK = 0xFFEFF2F5;
constexpr uint32_t CELL_FULL = 0xFF48B262;
constexpr uint32_t CELL_LOW = 0xFF4A34D6;
constexpr double BATTERY_PERIOD = 10.0;

const FloppyLook &FloppyLook::Get() {
	static const FloppyLook look = [] {
		auto is = [](const char *name, std::string_view value) {
			const char *set = std::getenv(name);
			return set && value == set;
		};
		FloppyLook l;
		l.light = is("FLOPPY_APPEARANCE", "light");
		l.clock24h = !is("FLOPPY_CLOCK_24H", "0");
		l.batteryIcon = !is("FLOPPY_BATTERY", "percent");
		l.batteryPercent = !is("FLOPPY_BATTERY", "icon");
		return l;
	}();
	return look;
}

bool FloppyFrench() {
	return startsWith(g_Config.sLanguageIni, "fr");
}

std::string FloppyTime(const tm &time) {
	if (FloppyLook::Get().clock24h)
		return StringFromFormat("%d:%02d", time.tm_hour, time.tm_min);
	return StringFromFormat("%d:%02d %s", time.tm_hour % 12 ? time.tm_hour % 12 : 12, time.tm_min, time.tm_hour < 12 ? "AM" : "PM");
}

std::string FloppyDate(time_t when) {
	static const char *const french[] = { "JANV", "FÉVR", "MARS", "AVR", "MAI", "JUIN", "JUIL", "AOÛT", "SEPT", "OCT", "NOV", "DÉC" };
	static const char *const english[] = { "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC" };
	tm time{};
	localtime_r(&when, &time);
	const std::string clock = FloppyTime(time);
	if (FloppyFrench())
		return StringFromFormat("%d %s %s", time.tm_mday, french[time.tm_mon], clock.c_str());
	return StringFromFormat("%s %d %s", english[time.tm_mon], time.tm_mday, clock.c_str());
}

void FloppyStatus::ReadBattery() {
	percent_ = -1;
	charging_ = false;
	std::vector<File::FileInfo> supplies;
	File::GetFilesInDir(Path("/sys/class/power_supply"), &supplies);
	for (const auto &supply : supplies) {
		std::string type, capacity, status;
		if (!File::ReadSysTextFileToString(supply.fullName / "type", &type) || !startsWith(type, "Battery"))
			continue;
		if (!File::ReadSysTextFileToString(supply.fullName / "capacity", &capacity))
			continue;
		percent_ = std::clamp(atoi(capacity.c_str()), 0, 100);
		charging_ = File::ReadSysTextFileToString(supply.fullName / "status", &status) && startsWith(status, "Charging");
		return;
	}
}

void FloppyStatus::Draw(FloppyCanvas &canvas) {
	const double now = time_now_d();
	if (now >= nextRead_) {
		nextRead_ = now + BATTERY_PERIOD;
		ReadBattery();
	}
	const FloppyLook &look = FloppyLook::Get();
	const int textY = 10;
	int x = 35;  // After the bolt's place.
	if (percent_ >= 0) {
		if (look.batteryIcon) {
			const int y = 11;
			canvas.Rect(x, y, 30, 2, HUD_INK);
			canvas.Rect(x, y + 16, 30, 2, HUD_INK);
			canvas.Rect(x, y + 2, 2, 14, HUD_INK);
			canvas.Rect(x + 28, y + 2, 2, 14, HUD_INK);
			canvas.Rect(x + 30, y + 4, 4, 10, HUD_INK);
			const int lit = (percent_ * 4 + 99) / 100;
			for (int cell = 0; cell < lit; cell++)
				canvas.Rect(x + 4 + cell * 6, y + 4, 4, 10, lit <= 1 ? CELL_LOW : CELL_FULL);
			x += 42;
		}
		if (look.batteryPercent)
			canvas.Text(kFloppyTall, StringFromFormat("%d%%", percent_), x, textY, FloppyCanvas::Ink::White);
	}
	const time_t when = time(nullptr);
	tm local{};
	localtime_r(&when, &local);
	const std::string clock = FloppyTime(local);
	canvas.Text(kFloppyTall, clock, canvas.Width() - 16 - FloppyCanvas::TextWidth(kFloppyTall, clock), textY, FloppyCanvas::Ink::White);
}
