#pragma once

#include <functional>
#include <memory>
#include <string>
#include <vector>

#include "Common/Render/ManagedTexture.h"
#include "Common/UI/View.h"
#include "UI/FloppyStatus.h"

// What the menu asks of the pause screen, which keeps every rule about states and leaving.
struct FloppyMenuActions {
	std::string statePrefix;
	bool canLeave = true;  // Eject and More: not while the game is starting.
	std::string warning;  // Said beside the slots, may be empty.
	std::function<bool(bool save)> canUseState;
	std::function<void(int slot, bool save)> runState;
	std::function<void()> resume;
	std::function<void()> more;
	std::function<void()> eject;
};

// Floppy's in-game menu over a PSP game: its rows, the states' slots, and the question before a
// state is overwritten. It takes the whole screen and all the buttons while it is there.
class FloppyMenuView : public UI::View {
public:
	explicit FloppyMenuView(FloppyMenuActions actions);
	~FloppyMenuView();

	bool Key(const KeyInput &key) override;
	void Draw(UIContext &dc) override;
	void DeviceLost() override;
	void DeviceRestored(Draw::DrawContext *draw) override;
	std::string DescribeText() const override;

private:
	enum class Page { Pause, Save, Load, Overwrite };
	enum Row { RESUME, SAVE, LOAD, MORE, EJECT, ROW_COUNT };
	struct Slot {
		int index;
		bool used;
		std::string date;
	};

	bool RowEnabled(int row) const;
	void Move(int step);
	void Accept();
	bool Back();
	void OpenSlots(bool save);
	void ShowPicture(Draw::DrawContext *draw);

	void DrawPause(FloppyCanvas &canvas);
	void DrawSlots(UIContext &dc, FloppyCanvas &canvas);
	void DrawQuestion(FloppyCanvas &canvas);
	void DrawBar(FloppyCanvas &canvas);

	FloppyMenuActions actions_;
	FloppyStatus status_;
	Page page_ = Page::Pause;
	int row_ = RESUME;
	std::vector<Slot> slots_;
	int picked_ = 0;

	Draw::Texture *sheet_ = nullptr;
	Draw::Texture *game_ = nullptr;
	bool loaded_ = false;
	std::unique_ptr<ManagedTexture> picture_;
	int pictureSlot_ = -1;
};
