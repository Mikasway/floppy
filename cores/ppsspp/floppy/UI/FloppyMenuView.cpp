#include <algorithm>
#include <cstdlib>

#include "Common/Data/Text/I18n.h"
#include "Common/File/DirListing.h"
#include "Common/File/FileUtil.h"
#include "Common/Input/InputState.h"
#include "Common/Input/KeyCodes.h"
#include "Common/Render/DrawBuffer.h"
#include "Common/StringUtils.h"
#include "Common/System/Display.h"
#include "Common/UI/Context.h"
#include "Common/UI/Root.h"
#include "Common/UI/ViewGroup.h"
#include "Core/Config.h"
#include "Core/SaveState.h"
#include "UI/FloppyMenuView.h"

using Ink = FloppyCanvas::Ink;

constexpr int BAR_H = 52;
constexpr int SHEET_W = 720, SHEET_H = 5 * BAR_H;
constexpr int ROW_PITCH = 52;
constexpr int POINTER_GAP = 28;
constexpr int SLOT_PITCH = 62, SLOTS_TOP = 84, SLOTS_SHOWN = 5, SLOTS_X = 52;
constexpr int PICTURE_W = 232, PICTURE_H = 140, PICTURE_Y = 112;
constexpr uint32_t BLACK = 0xFF000000;
constexpr uint32_t EDGE = 0xFF574D4D;
constexpr uint32_t GROUND = 0xFF1D1A1A;
constexpr uint32_t GOLD = 0xFF3FD2FF;
constexpr uint32_t GOLD_SHADE = 0xFF0096D8;

static std::string Word(const char *key, const char *english) {
	return std::string(GetI18NCategory(I18NCat::PAUSE)->T(key, english));
}

static std::string SlotName(int slot) {
	return ApplySafeSubstitutions(Word("Floppy Slot", "Slot %1"), slot + 1);
}

FloppyMenuView::FloppyMenuView(FloppyMenuActions actions)
	: View(new UI::AnchorLayoutParams(UI::FILL_PARENT, UI::FILL_PARENT)), actions_(std::move(actions)) {}

FloppyMenuView::~FloppyMenuView() {
	DeviceLost();
}

void FloppyMenuView::DeviceLost() {
	if (sheet_)
		sheet_->Release();
	if (game_)
		game_->Release();
	sheet_ = game_ = nullptr;
	loaded_ = false;
	picture_.reset();
	pictureSlot_ = -1;
}

// Everything is loaded again at the next drawing.
void FloppyMenuView::DeviceRestored(Draw::DrawContext *draw) {}

std::string FloppyMenuView::DescribeText() const {
	return "Floppy";
}

bool FloppyMenuView::RowEnabled(int row) const {
	switch (row) {
	case SAVE: return actions_.canUseState(true) && g_Config.iSaveStateSlotCount > 0;
	case LOAD: return actions_.canUseState(false) && SaveState::GetNewestSlot(actions_.statePrefix) >= 0;
	case MORE:
	case EJECT: return actions_.canLeave;
	default: return true;
	}
}

void FloppyMenuView::OpenSlots(bool save) {
	slots_.clear();
	picked_ = 0;
	for (int i = 0; i < g_Config.iSaveStateSlotCount; i++) {
		const bool used = SaveState::HasSaveInSlot(actions_.statePrefix, i);
		if (!used && !save)
			continue;
		if (i == SaveState::GetCurrentSlot())
			picked_ = (int)slots_.size();
		std::string date;
		File::FileInfo info;
		if (used && File::GetFileInfo(SaveState::GenerateSaveSlotPath(actions_.statePrefix, i, "ppst"), &info))
			date = FloppyDate((time_t)info.mtime);
		slots_.push_back({ i, used, date });
	}
	if (!slots_.empty())
		page_ = save ? Page::Save : Page::Load;
}

void FloppyMenuView::Move(int step) {
	if (page_ == Page::Pause) {
		do {
			row_ = (row_ + step + ROW_COUNT) % ROW_COUNT;
		} while (!RowEnabled(row_));
	} else if (page_ != Page::Overwrite) {
		const int count = (int)slots_.size();
		picked_ = (picked_ + step + count) % count;
	}
	UI::PlayUISound(UI::UISound::SELECT);
}

void FloppyMenuView::Accept() {
	UI::PlayUISound(UI::UISound::CONFIRM);
	const int slot = page_ == Page::Pause ? -1 : slots_[picked_].index;
	switch (page_) {
	case Page::Pause:
		if (!RowEnabled(row_))
			return;
		switch (row_) {
		case RESUME: actions_.resume(); break;
		case SAVE: OpenSlots(true); break;
		case LOAD: OpenSlots(false); break;
		case MORE: actions_.more(); break;
		case EJECT: actions_.eject(); break;
		}
		break;
	case Page::Save:
		// Asked again: what is on the card now is what a save would replace.
		if (slots_[picked_].used || SaveState::HasSaveInSlot(actions_.statePrefix, slot)) {
			page_ = Page::Overwrite;
		} else {
			page_ = Page::Pause;
			actions_.runState(slot, true);
		}
		break;
	case Page::Overwrite:
		page_ = Page::Pause;
		actions_.runState(slot, true);
		break;
	case Page::Load:
		page_ = Page::Pause;
		actions_.runState(slot, false);
		break;
	}
}

// False on the first page: the pause screen closes itself.
bool FloppyMenuView::Back() {
	if (page_ == Page::Pause)
		return false;
	page_ = page_ == Page::Overwrite ? Page::Save : Page::Pause;
	UI::PlayUISound(UI::UISound::BACK);
	return true;
}

bool FloppyMenuView::Key(const KeyInput &key) {
	if (!(key.flags & KeyInputFlags::DOWN))
		return false;
	if (key.keyCode == NKCODE_DPAD_UP || key.keyCode == NKCODE_DPAD_DOWN) {
		Move(key.keyCode == NKCODE_DPAD_UP ? -1 : 1);
		return true;
	}
	if (key.flags & KeyInputFlags::IS_REPEAT)
		return true;
	if (UI::IsEscapeKey(key))
		return Back();
	if (UI::IsAcceptKey(key)) {
		Accept();
		return true;
	}
	return false;
}

void FloppyMenuView::ShowPicture(Draw::DrawContext *draw) {
	const Slot &slot = slots_[picked_];
	if (slot.index == pictureSlot_)
		return;
	pictureSlot_ = slot.index;
	picture_.reset();
	if (slot.used && SaveState::HasScreenshotInSlot(actions_.statePrefix, slot.index))
		picture_ = std::make_unique<ManagedTexture>(draw, SaveState::GenerateSaveSlotPath(actions_.statePrefix, slot.index, SaveState::SCREENSHOT_EXTENSION).ToString());
}

void FloppyMenuView::Draw(UIContext &dc) {
	if (!loaded_) {
		loaded_ = true;
		sheet_ = CreateTextureFromFile(dc.GetDrawContext(), "floppy-menu.png", ImageFileType::PNG, false);
		const char *game = std::getenv("FLOPPY_GAME_PICTURE");
		if (game && *game)
			game_ = CreateTextureFromFile(dc.GetDrawContext(), game, ImageFileType::PNG, false);
	}
	FloppyCanvas canvas(dc);
	canvas.Begin();
	canvas.Rect(0, 0, canvas.Width(), canvas.Height() - BAR_H, 0xCC000000);
	canvas.End();
	if (page_ == Page::Pause) {
		DrawPause(canvas);
	} else {
		DrawSlots(dc, canvas);
		if (page_ == Page::Overwrite)
			DrawQuestion(canvas);
	}
	DrawBar(canvas);
}

void FloppyMenuView::DrawPause(FloppyCanvas &canvas) {
	const std::string words[ROW_COUNT] = {
		Word("Floppy Resume", "Resume"), Word("Floppy Save State", "Save"), Word("Floppy Load State", "Load"),
		Word("Floppy More", "More"), Word("Floppy Eject", "Eject"),
	};
	int widest = 0;
	for (const auto &word : words)
		widest = std::max(widest, FloppyCanvas::TextWidth(kFloppyTall, word));
	const int left = (canvas.Width() - widest) / 2;
	const int top = (canvas.Height() - BAR_H - ROW_COUNT * ROW_PITCH) / 2 + 16;
	canvas.Begin();
	status_.Draw(canvas);
	for (int row = 0; row < ROW_COUNT; row++) {
		const int y = top + row * ROW_PITCH;
		const bool lit = row == row_;
		if (lit)
			canvas.Pointer(left - POINTER_GAP, y, kFloppyTall.cap);
		canvas.Text(kFloppyTall, words[row], left, y, !RowEnabled(row) ? Ink::Hollow : lit ? Ink::Gold : Ink::Dim);
	}
	canvas.End();
	if (sheet_ && status_.Charging())
		canvas.Image(sheet_, 16, 13, 14, 14, 60.0f / SHEET_W, 4.0f * BAR_H / SHEET_H, 74.0f / SHEET_W, (4.0f * BAR_H + 14) / SHEET_H);
}

static void DrawHeader(FloppyCanvas &canvas, const std::string &title) {
	const int w = 66 + FloppyCanvas::TextWidth(kFloppyTall, title), x = (canvas.Width() - w) / 2;
	canvas.CutRect(x, -8, w, 48, BLACK);
	canvas.CutRect(x + 2, -6, w - 4, 44, GOLD);
	canvas.CutRect(x + 2, 34, w - 4, 4, GOLD_SHADE);
	canvas.CutRect(x + 4, -4, w - 8, 40, BLACK);
	canvas.CutRect(x + 6, -2, w - 12, 36, GROUND);
	canvas.Text(kFloppyTall, title, x + 33, 8, Ink::White);
}

void FloppyMenuView::DrawSlots(UIContext &dc, FloppyCanvas &canvas) {
	const Slot &slot = slots_[picked_];
	const int pictureX = canvas.Width() - PICTURE_W - 30, middle = pictureX + PICTURE_W / 2;
	const std::string empty = Word("Floppy Empty Slot", "Empty");
	canvas.Begin();
	DrawHeader(canvas, page_ == Page::Load ? Word("Floppy Load State", "Load") : Word("Floppy Save State", "Save"));

	const int count = (int)slots_.size();
	const int first = std::clamp(picked_ - SLOTS_SHOWN / 2, 0, std::max(0, count - SLOTS_SHOWN));
	for (int i = first; i < std::min(count, first + SLOTS_SHOWN); i++) {
		const int y = SLOTS_TOP + (i - first) * SLOT_PITCH;
		const bool lit = i == picked_;
		if (lit) {
			canvas.Rect(24, y - 12, pictureX - 48, 56, 0x16FFFFFF);
			canvas.Pointer(28, y - 2, kFloppyTitle.cap);
		}
		canvas.Text(kFloppyTitle, SlotName(slots_[i].index), SLOTS_X, y - 2, lit ? Ink::Gold : Ink::Dim);
		canvas.Text(kFloppySmall, slots_[i].used ? slots_[i].date : empty, SLOTS_X, y + 22, lit ? Ink::White : Ink::Dim);
	}

	canvas.Rect(pictureX, PICTURE_Y, PICTURE_W, PICTURE_H, BLACK);
	canvas.Rect(pictureX + 2, PICTURE_Y + 2, PICTURE_W - 4, PICTURE_H - 4, EDGE);
	canvas.Rect(pictureX + 4, PICTURE_Y + 4, PICTURE_W - 8, PICTURE_H - 8, BLACK);
	auto centred = [&](const FloppyFace &face, const std::string &text, int y, Ink ink) {
		canvas.Text(face, text, middle - FloppyCanvas::TextWidth(face, text) / 2, y, ink);
	};
	ShowPicture(dc.GetDrawContext());
	Draw::Texture *picture = picture_ ? picture_->GetTexture() : nullptr;
	if (!slot.used)
		centred(kFloppySmall, empty, PICTURE_Y + PICTURE_H / 2 - 6, Ink::Dim);
	else if (!picture_ || picture_->Failed())
		centred(kFloppySmall, Word("Floppy No Picture", "No picture"), PICTURE_Y + PICTURE_H / 2 - 6, Ink::Dim);
	centred(kFloppyTitle, SlotName(slot.index), PICTURE_Y + PICTURE_H + 16, Ink::White);
	if (slot.used)
		centred(kFloppySmall, slot.date, PICTURE_Y + PICTURE_H + 42, Ink::Dim);
	canvas.End();

	if (picture) {
		// The whole picture, as large as the frame holds it.
		const int roomW = PICTURE_W - 12, roomH = PICTURE_H - 12;
		const float scale = std::min((float)roomW / picture->Width(), (float)roomH / picture->Height());
		const int w = (int)(picture->Width() * scale), h = (int)(picture->Height() * scale);
		canvas.Image(picture, pictureX + (PICTURE_W - w) / 2, PICTURE_Y + (PICTURE_H - h) / 2, w, h);
	}
	if (!actions_.warning.empty()) {
		const float sx = g_display.dpi_scale_x, sy = g_display.dpi_scale_y;
		dc.SetFontStyle(dc.GetTheme().uiFontSmall);
		dc.DrawTextRect(actions_.warning, Bounds(pictureX * sx, (PICTURE_Y + PICTURE_H + 64) * sy, PICTURE_W * sx, 100 * sy), GOLD, ALIGN_HCENTER | FLAG_WRAP_TEXT);
	}
}

void FloppyMenuView::DrawQuestion(FloppyCanvas &canvas) {
	const Slot &slot = slots_[picked_];
	const std::string title = ApplySafeSubstitutions(Word("Floppy Overwrite", "Overwrite slot %1?"), slot.index + 1);
	const std::string detail = slot.date.empty() ? Word("Floppy State Lost", "Its state will be lost.")
		: ApplySafeSubstitutions(Word("Floppy State Of Lost", "The state of %1 will be lost."), slot.date);
	const int titleW = FloppyCanvas::TextWidth(kFloppyTall, title), detailW = FloppyCanvas::TextWidth(kFloppySmall, detail);
	const int w = std::max(titleW, detailW) + 72, h = 116;
	const int x = (canvas.Width() - w) / 2, y = (canvas.Height() - BAR_H - h) / 2;
	canvas.Begin();
	canvas.Rect(0, 0, canvas.Width(), canvas.Height() - BAR_H, 0xCD000000);
	canvas.Rect(x, y, w, h, BLACK);
	canvas.Rect(x + 2, y + 2, w - 4, h - 4, EDGE);
	canvas.Rect(x + 4, y + 4, w - 8, h - 8, GROUND);
	canvas.Text(kFloppyTall, title, (canvas.Width() - titleW) / 2, y + 30, Ink::White);
	canvas.Text(kFloppySmall, detail, (canvas.Width() - detailW) / 2, y + 72, Ink::White);
	canvas.End();
}

// The bar, the slot with the game in it, and what B and A do on this page.
void FloppyMenuView::DrawBar(FloppyCanvas &canvas) {
	const int width = canvas.Width(), top = canvas.Height() - BAR_H;
	const bool light = FloppyLook::Get().light;
	std::string back, accept;
	switch (page_) {
	case Page::Pause: back = Word("Floppy Resume", "Resume"); accept = Word("Floppy Choose", "Choose"); break;
	case Page::Save: back = Word("Floppy Back", "Back"); accept = Word("Floppy Save State", "Save"); break;
	case Page::Load: back = Word("Floppy Back", "Back"); accept = Word("Floppy Load State", "Load"); break;
	case Page::Overwrite: back = Word("Floppy Cancel", "Cancel"); accept = Word("Floppy Overwrite Button", "Overwrite"); break;
	}
	if (sheet_) {
		auto band = [&](int row) {
			const float cut = std::max(0, SHEET_W - width) / 2.0f / SHEET_W;
			canvas.Image(sheet_, 0, top, width, BAR_H, cut, (float)row * BAR_H / SHEET_H, 1.0f - cut, (float)(row + 1) * BAR_H / SHEET_H);
		};
		band(light ? 2 : 0);
		// The top of the game, its foot past the screen's. At its own size, as slot seats a UMD.
		if (game_)
			canvas.Image(game_, (width - game_->Width()) / 2, top + 6, game_->Width(), BAR_H - 6, 0.0f, 0.0f, 1.0f, (float)(BAR_H - 6) / game_->Height());
		band(light ? 3 : 1);
		auto button = [&](int index, int x) {
			canvas.Image(sheet_, x, top, 30, BAR_H, index * 30.0f / SHEET_W, 4.0f * BAR_H / SHEET_H, (index + 1) * 30.0f / SHEET_W, 1.0f);
		};
		button(1, 12);
		button(0, width - 42);
	}
	const Ink ink = light ? Ink::OnLight : Ink::White;
	canvas.Begin();
	canvas.Text(kFloppySmall, back, 45, top + 23, ink);
	canvas.Text(kFloppySmall, accept, width - 45 - FloppyCanvas::TextWidth(kFloppySmall, accept), top + 23, ink);
	canvas.End();
}
