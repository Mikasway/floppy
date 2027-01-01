use slot_store::{parse_stamp, Zone, FF_SPEEDS};
use slot_ui::{
    date_time_text, quick_label_face, quick_value_face, ClockPicker, ClockRow, QuickRow,
    QuickValue, UndoFace, MENU_PAD,
};

fn inked(f: &UndoFace, x: u32, y: u32) -> bool {
    f.rgba[((y * f.w + x) * 4 + 3) as usize] > 128
}

fn ink_columns(f: &UndoFace) -> (u32, u32) {
    let cols: Vec<u32> = (0..f.w)
        .filter(|&x| (0..f.h).any(|y| inked(f, x, y)))
        .collect();
    (
        *cols.first().expect("an empty face"),
        *cols.last().expect("an empty face"),
    )
}

#[test]
fn the_type_sits_exactly_menu_pad_in_from_both_sides_of_its_face() {
    for f in [
        quick_label_face(QuickRow::FastForwardSound, true),
        quick_label_face(QuickRow::Rumble, true),
        quick_value_face("Off", false),
        quick_value_face(QuickValue::Speed6.text(), true),
        quick_value_face("SEP 15 16:35", true),
    ] {
        let (first, last) = ink_columns(&f);
        let right = f.w - 1 - MENU_PAD;
        assert!(
            (MENU_PAD..MENU_PAD + 4).contains(&first),
            "ink starts at {first} of {}",
            f.w
        );
        assert!(
            (right - 4..=right).contains(&last),
            "ink ends at {last} of {}",
            f.w
        );
    }
}

#[test]
fn a_long_label_is_set_as_large_as_a_short_one() {
    let tall = |f: &UndoFace| {
        (0..f.h)
            .filter(|&y| (0..f.w).any(|x| inked(f, x, y)))
            .count()
    };
    let long = tall(&quick_label_face(QuickRow::FastForwardSound, true));
    let short = tall(&quick_label_face(QuickRow::Rumble, true));
    assert!(long + 1 >= short, "{long} rows of ink against {short}");
}

#[test]
fn the_fast_forward_row_offers_off_a_slow_speed_and_the_four_ceilings() {
    assert_eq!(FF_SPEEDS, [0, 6, 8, 12, 16, 24]);
    assert_eq!(
        FF_SPEEDS.map(QuickValue::speed),
        [
            Some(QuickValue::Off),
            Some(QuickValue::Speed1_5),
            Some(QuickValue::Speed2),
            Some(QuickValue::Speed3),
            Some(QuickValue::Speed4),
            Some(QuickValue::Speed6),
        ]
    );
    assert_eq!(QuickValue::Speed1_5.text(), "1.5×");
    for other in [1, 2, 3, 4, 5, 7, 9, 28, 255] {
        assert_eq!(
            QuickValue::speed(other),
            None,
            "{other} quarters is not a value the row has"
        );
    }
}

#[test]
fn the_rows_run_in_the_order_the_user_chose() {
    assert_eq!(
        QuickRow::MAIN.map(QuickRow::label),
        ["Search", "Shelf", "Gameplay", "Controls", "Screen", "Tools", "System", "Turn Off Music"]
    );
    assert_eq!(
        QuickRow::GENERAL.map(QuickRow::label),
        [
            "Theme",
            "Wallpaper",
            "Wallpaper Tint",
            "Shelf Mode",
            "Sort By",
            "Shelf View",
            "Mystery Box",
            "Recents",
            "Game Titles",
            "Year Review",
            "Idle TV",
            "Ambience",
            "Accessibility",
            "Kid Mode",
            "Kid Shelf",
            "Choose Games"
        ]
    );
    assert_eq!(
        QuickRow::SYSTEM.map(QuickRow::label),
        [
            "Wi-Fi",
            "Bluetooth Headset",
            "Date & Time",
            "Nickname",
            "Language",
            "Boot Screen",
            "Lid Power Off",
            "Battery Display",
            "Notes",
            "Description",
            "Box",
            "Preview",
            "Guide",
            "Booklet",
            "Kept Copies",
            "Check Games",
            "Check for Updates",
            "Test Versions",
            "About"
        ]
    );
    assert_eq!(
        QuickRow::NETWORK.map(QuickRow::label).to_vec(),
        tools_labels()
    );
    assert_eq!(
        QuickRow::CONTROL_PAGES.map(QuickRow::label),
        ["Shelf", "Collections", "Shortcuts", "In-Game"]
    );
    assert_eq!(
        QuickRow::SHELF_KEYS.map(QuickRow::label),
        [
            "Previous Shelf",
            "Next Shelf",
            "Favorite",
            "Remove Recent",
            "Status (Hold X)"
        ]
    );
    assert_eq!(
        QuickRow::SCREEN.map(QuickRow::label),
        [
            "General",
            "Game Boy Advance",
            "Game Boy Color",
            "Game Boy",
            "NES",
            "Super Nintendo",
            "Mega Drive",
            "Master System",
            "Game Gear",
            "PlayStation",
            "Dreamcast",
            "PSP",
            "Neo Geo",
            "TIC-80",
            "This game's screen"
        ]
    );
    assert_eq!(
        QuickRow::SCREEN_GENERAL.map(QuickRow::label),
        ["Brightness", "Blue Light", "Saturation", "Contrast"]
    );
    assert_eq!(
        QuickRow::SCREEN_GBA.map(QuickRow::label),
        [
            "Picture profile",
            "Shader",
            "Overlay",
            "Color Correction",
            "Frame Blending",
            "Bezel",
            "Scale"
        ]
    );
    assert_eq!(
        QuickRow::SCREEN_GBC.map(QuickRow::label),
        [
            "Picture profile",
            "Shader",
            "Overlay",
            "Color Correction",
            "Frame Blending",
            "Bezel",
            "Scale",
            "Stretch"
        ]
    );
    assert_eq!(
        QuickRow::SCREEN_GB.map(QuickRow::label),
        [
            "Picture profile",
            "Shader",
            "Overlay",
            "Color Correction",
            "Frame Blending",
            "Palette",
            "Bezel",
            "Scale",
            "Stretch"
        ]
    );
    assert_eq!(
        QuickRow::GAME.map(QuickRow::label),
        [
            "Fast Forward",
            "Fast Forward Sound",
            "Rewind",
            "Preemptive Frames",
            "SNES Core",
            "Neo Geo BIOS",
            "Neo Geo Region",
            "Game Language",
            "Rumble",
            "Left Stick as D-Pad",
            "Resume on Insert",
            "Resume on Power On"
        ]
    );
    let opens: Vec<QuickRow> = QuickRow::ALL.into_iter().filter(|r| r.opens()).collect();
    assert_eq!(
        opens,
        [
            QuickRow::Screen,
            QuickRow::DateTime,
            QuickRow::About,
            QuickRow::Game,
            QuickRow::KidGames,
            QuickRow::Resume,
            QuickRow::PhonePad,
            QuickRow::States,
            QuickRow::Screenshots,
            QuickRow::Settings,
            QuickRow::ExitGame,
            QuickRow::UndoReset,
            QuickRow::PlayScreen,
            QuickRow::PlayGameplay,
            QuickRow::ScreenGba,
            QuickRow::ScreenGbc,
            QuickRow::ScreenGb,
            QuickRow::General,
            QuickRow::PlayControls,
            QuickRow::Shortcuts,
            QuickRow::FetchArt,
            QuickRow::ReplaceArt,
            #[cfg(feature = "nds")]
            QuickRow::FetchBoxArt,
            QuickRow::Controls,
            QuickRow::ControlsShelf,
            QuickRow::ControlsCollections,
            QuickRow::ControlsInGame,
            QuickRow::ScreenGeneral,
            QuickRow::UndoSave,
            QuickRow::UndoLoad,
            QuickRow::Guide,
            QuickRow::Network,
            QuickRow::Wifi,
            QuickRow::Networks,
            QuickRow::Headset,
            QuickRow::CheckUpdates,
            QuickRow::Server,
            QuickRow::Romm,
            QuickRow::Nickname,
            QuickRow::RommServer,
            QuickRow::RommPort,
            QuickRow::RommPair,
            QuickRow::NasCopy,
            QuickRow::RommDisconnect,
            QuickRow::Sync,
            QuickRow::SyncNow,
            QuickRow::SyncLink,
            QuickRow::SyncJoin,
            QuickRow::SyncUnlink,
            QuickRow::Finished,
            QuickRow::Cheats,
            QuickRow::System,
            QuickRow::ChooseFrench,
            QuickRow::ChooseEnglish,
            QuickRow::ScreenNes,
            QuickRow::ScreenSnes,
            QuickRow::ScreenMd,
            QuickRow::ScreenSms,
            QuickRow::ScreenGg,
            QuickRow::ScreenPs1,
            QuickRow::ScreenDc,
            QuickRow::ScreenPsp,
            QuickRow::ScreenNeoGeo,
            QuickRow::ScreenTic80,
            QuickRow::ScreenThisGame,
            QuickRow::PlayScreenThisGame,
            QuickRow::RestoreGameScreen,
            QuickRow::Achievements,
            QuickRow::Ra,
            QuickRow::RaSignIn,
            QuickRow::RaSignOut,
            QuickRow::Search,
            QuickRow::Save,
            QuickRow::Load,
            QuickRow::More,
            QuickRow::CheckGames,
            QuickRow::Notes,
            QuickRow::Accessibility,
            QuickRow::KeptCopies,
            QuickRow::GameNotes,
            QuickRow::Booklet,
            QuickRow::GameBooklet,
            QuickRow::GameGuide,
            QuickRow::GameBox,
            QuickRow::GamePreview,
            QuickRow::GameDescription,
            QuickRow::ShelfDescription,
            QuickRow::MysteryBox,
            QuickRow::Ambience,
            QuickRow::GameControls,
            QuickRow::RestoreLocalControls,
            QuickRow::TurnOffMusic,
        ]
    );
    for page in [
        &QuickRow::MAIN[..],
        &QuickRow::SCREEN[..],
        &QuickRow::SCREEN_GENERAL[..],
        &QuickRow::GAME[..],
        &QuickRow::GENERAL[..],
        &QuickRow::ACCESSIBILITY[..],
        &QuickRow::AMBIENCE[..],
        &QuickRow::SYSTEM[..],
        &QuickRow::NETWORK[..],
        &QuickRow::ROMM[..],
        &QuickRow::PLAY[..],
        &QuickRow::MORE[..],
        &QuickRow::SETTINGS[..],
        &QuickRow::PLAY_SCREEN[..],
        &QuickRow::SCREEN_GBA[..],
        &QuickRow::SCREEN_GBC[..],
        &QuickRow::SCREEN_GB[..],
    ] {
        for &row in page {
            assert_eq!(row.page(), page, "{row:?}");
        }
    }
}

#[test]
fn a_hidden_row_is_stepped_over_and_takes_no_place() {
    let hidden = [QuickRow::WallpaperTint, QuickRow::DateTime];
    assert_eq!(QuickRow::Wallpaper.down(&hidden), QuickRow::ShelfMode);
    assert_eq!(QuickRow::ShelfMode.up(&hidden), QuickRow::Wallpaper);
    assert_eq!(QuickRow::Theme.up(&hidden), QuickRow::KidGames);
    assert_eq!(QuickRow::ShelfMode.position(&hidden), 2);
    assert_eq!(QuickRow::Wallpaper.down(&[]), QuickRow::WallpaperTint);
    assert_eq!(QuickRow::ShelfMode.position(&[]), 3);
    assert_eq!(
        slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::ShelfMode, &hidden)
            - slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::Wallpaper, &hidden),
        slot_ui::QUICK_PITCH
    );
}

#[test]
fn the_values_read_as_the_menu_prints_them() {
    assert_eq!(
        QuickValue::ALL.map(QuickValue::text),
        [
            "1.5×",
            "2×",
            "3×",
            "4×",
            "6×",
            "On",
            "Off",
            "LCD",
            "Grid",
            "Dot",
            "Simpletex",
            "Shimmerless",
            "Dark",
            "Light",
            "Show",
            "Hide",
            "25%",
            "45%",
            "65%",
            "1 min",
            "3 min",
            "5 min",
            "10 min",
            "15 min",
            "30 min",
            "0",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "9",
            "10",
            "11",
            "12",
            "13",
            "14",
            "15",
            "SP Screen",
            "Integer",
            "Fit",
            "Classic",
            "Full Screen",
            "Mix",
            "Ghosting",
            "HTTPS",
            "HTTP",
            "All",
            "Collections",
            "One Shelf",
            "Shelves",
            "Both",
            "Icon",
            "Percentage",
            "Crisp",
            "Sharp",
            "Smooth",
            "Scanlines",
            "CRT",
            "LCD 1x",
            "LCD PSP",
            "Old TV 1",
            "Old TV 2",
            "Old TV 3",
            "Clear pixels 1",
            "Clear pixels 2",
            "Clear pixels 3",
            "Handheld",
            "Living room",
            "Vivid",
            "Evening",
            "Français",
            "English",
            "Deutsch",
            "Español",
            "Italiano",
            "Same as Floppy",
            "Snes9x 2005",
            "Snes9x",
            "Auto",
            "AES",
            "MVS",
            "Universe BIOS",
            "Europe",
            "USA",
            "Japan",
            "Name",
            "Last Played",
            "Play Time",
            "Recently Added",
            "Cartridges",
            "List",
            "None",
            "To Try",
            "Playing",
            "On Hold",
            "Finished",
            "Original",
            "Ocean",
            "Forest",
            "Ember",
            "Plum",
            "This game",
            "This console",
            "Top Screen",
            "Bottom Screen",
            "Both (70%)",
            "Controller",
            "No Music",
        ]
    );
    assert_eq!(QuickValue::flag(true), QuickValue::On);
    assert_eq!(QuickValue::flag(false), QuickValue::Off);
}

#[test]
fn the_date_and_time_read_as_a_month_a_day_and_the_carousels_clock() {
    let at = |stamp: &str, h24| date_time_text(parse_stamp(stamp).expect("a stamp"), h24);
    assert_eq!(at("2026-09-15_16-35-00", true), "SEP 15 16:35");
    assert_eq!(at("2027-01-05_04-07-59", true), "JAN 5 04:07");
    assert_eq!(at("2026-09-15_16-35-00", false), "SEP 15 4:35 PM");
}

#[test]
fn a_picker_for_a_set_clock_starts_at_the_local_time_in_its_city() {
    let utc = parse_stamp("2026-09-15_21-35-42").expect("a stamp");
    let ny = Zone::parse("America/New_York").expect("New York");
    let p = ClockPicker::new(utc, ny, true);
    assert_eq!(p.zone(), ny);
    assert_eq!(
        p.secs(),
        utc - 42,
        "the picker does not show the minute it was opened in"
    );
    assert_eq!(p.value_text(ClockRow::Date), "SEP 15 2026");
    assert_eq!(p.value_text(ClockRow::Time), "17:35");
}

#[test]
fn a_value_is_grey_until_its_row_is_in_hand() {
    let inkiest = |lit| {
        let f = quick_value_face("4×", lit);
        f.rgba
            .chunks(4)
            .filter(|p| p[3] == 255)
            .map(|p| p[0])
            .max()
            .expect("an empty face")
    };
    assert!(inkiest(true) >= 0xe0);
    assert!((0x90..=0xb0).contains(&inkiest(false)));
}

#[test]
fn the_pointer_is_a_crisp_pixel_arrow_in_the_menus_ink() {
    let p = slot_ui::quick_pointer_face();
    assert_eq!(p.w, 12);
    let opaque: Vec<&[u8]> = p.rgba.chunks(4).filter(|c| c[3] > 0).collect();
    assert!(!opaque.is_empty(), "an empty pointer");
    assert!(opaque.iter().any(|c| c[..3] == [0, 0, 0]), "the pointer lost its shadow");
    assert!(opaque.iter().any(|c| c[0] >= 0xe0), "the pointer lost its light edge");
    assert!(
        p.rgba.chunks(4).all(|c| c[3] == 0 || c[3] == 0xff),
        "the arrow was smoothed, not drawn in pixels"
    );
}

#[test]
fn a_label_is_grey_until_its_row_is_in_hand() {
    let inkiest = |lit| {
        let f = quick_label_face(QuickRow::Rumble, lit);
        f.rgba
            .chunks(4)
            .filter(|p| p[3] == 255)
            .map(|p| p[0])
            .max()
            .expect("an empty face")
    };
    assert!(inkiest(true) >= 0xe0);
    assert!((0x90..=0xb0).contains(&inkiest(false)));
}

#[test]
fn the_in_game_pages_hold_their_rows_in_order() {
    assert_eq!(
        QuickRow::PLAY,
        [
            QuickRow::Resume,
            QuickRow::Save,
            QuickRow::Load,
            QuickRow::More,
            QuickRow::ExitGame
        ]
    );
    assert_eq!(
        QuickRow::MORE,
        [
            QuickRow::UndoSave,
            QuickRow::UndoLoad,
            QuickRow::UndoReset,
            QuickRow::States,
            QuickRow::Finished,
            QuickRow::Settings,
            QuickRow::Guide,
            QuickRow::Booklet,
            QuickRow::Notes,
            QuickRow::GameDescription,
            QuickRow::Cheats,
            QuickRow::Disc,
            QuickRow::PlayerOne,
            QuickRow::PhonePad,
            QuickRow::Screenshots,
            QuickRow::Achievements,
            QuickRow::GameHardcore,
            QuickRow::GameControls,
        ]
    );
    assert_eq!(
        QuickRow::SETTINGS.map(QuickRow::label),
        ["Screen", "Gameplay", "Controls"]
    );
    assert_eq!(
        QuickRow::CONTROLS.map(QuickRow::label),
        [
            "Up", "Down", "Left", "Right", "A Button", "B Button", "Select Button", "Start Button", "L Button",
            "R Button", "Turbo A", "Turbo B"
        ]
    );
    assert_eq!(
        QuickRow::PLAY_SCREEN,
        [
            QuickRow::Shader,
            QuickRow::Overlay,
            QuickRow::Bezel,
            QuickRow::Scale,
            QuickRow::Stretch,
            QuickRow::Palette,
            QuickRow::ColourCorrection,
            QuickRow::Blending,
            QuickRow::PlayBrightness,
            QuickRow::PlayBlueLight,
            QuickRow::PlaySaturation,
            QuickRow::PlayContrast,
            QuickRow::PlayScreenThisGame
        ]
    );
    for row in QuickRow::PLAY {
        assert_eq!(row.parent_in_game(), None, "{row:?}");
    }
    for row in QuickRow::MORE {
        assert_eq!(row.parent_in_game(), Some(QuickRow::More), "{row:?}");
    }
}

#[test]
fn in_game_pages_climb_back_through_settings() {
    assert_eq!(QuickRow::Settings.child(), Some(QuickRow::PlayScreen));
    assert_eq!(QuickRow::PlayScreen.child(), Some(QuickRow::Shader));
    assert_eq!(
        QuickRow::PlayBrightness.parent_in_game(),
        Some(QuickRow::PlayScreen)
    );
    assert_eq!(QuickRow::PlayGameplay.child(), Some(QuickRow::FastForward));
    assert_eq!(
        QuickRow::Shader.parent_in_game(),
        Some(QuickRow::PlayScreen)
    );
    assert_eq!(
        QuickRow::PlayGameplay.parent_in_game(),
        Some(QuickRow::Settings)
    );
    assert_eq!(
        QuickRow::Rumble.parent_in_game(),
        Some(QuickRow::PlayGameplay)
    );
    assert_eq!(QuickRow::Rumble.parent(), Some(QuickRow::Game));
}

#[test]
fn in_game_rows_read_as_the_menu_shows_them() {
    let labels = [
        (QuickRow::Resume, "Resume"),
        (QuickRow::States, "States"),
        (QuickRow::Settings, "Settings"),
        (QuickRow::Save, "Save"),
        (QuickRow::Load, "Load"),
        (QuickRow::More, "More"),
        (QuickRow::ExitGame, "Eject"),
        (QuickRow::PlayScreen, "Screen"),
        (QuickRow::PlayGameplay, "Gameplay"),
        (QuickRow::Shader, "Shader"),
        (QuickRow::ColourCorrection, "Color Correction"),
        (QuickRow::Palette, "Palette"),
        (QuickRow::PlayBrightness, "Brightness"),
        (QuickRow::PlayBlueLight, "Blue Light"),
    ];
    for (row, label) in labels {
        assert_eq!(row.label(), label);
    }
    for row in QuickRow::PLAY.into_iter().chain(QuickRow::MORE).chain(QuickRow::SETTINGS) {
        assert!(row.centred(), "{row:?}");
    }
    for row in QuickRow::PLAY_SCREEN {
        assert_eq!(row.opens(), row == QuickRow::PlayScreenThisGame, "{row:?}");
        assert!(!row.centred(), "{row:?}");
    }
    assert!(QuickRow::General.centred());
    assert!(QuickRow::System.centred());
    assert!(!QuickRow::Rumble.centred());
}

#[test]
fn a_hidden_palette_and_bezel_leave_ten_screen_rows() {
    let hidden = [QuickRow::Palette, QuickRow::Bezel, QuickRow::Overlay];
    assert_eq!(
        QuickRow::Shader.shown(&hidden),
        vec![
            QuickRow::Shader,
            QuickRow::Scale,
            QuickRow::Stretch,
            QuickRow::ColourCorrection,
            QuickRow::Blending,
            QuickRow::PlayBrightness,
            QuickRow::PlayBlueLight,
            QuickRow::PlaySaturation,
            QuickRow::PlayContrast,
            QuickRow::PlayScreenThisGame
        ]
    );
    assert_eq!(QuickRow::PlayScreenThisGame.down(&hidden), QuickRow::Shader);
}

#[test]
fn the_in_game_screen_panel_shows_three_rows_and_scrolls_the_rest() {
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::Shader,
            &[QuickRow::Overlay]
        ),
        (0, 3)
    );
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::Bezel,
            &[QuickRow::Overlay]
        ),
        (0, 3)
    );
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::Scale,
            &[QuickRow::Overlay]
        ),
        (1, 3)
    );
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::Stretch,
            &[QuickRow::Overlay]
        ),
        (2, 3)
    );
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::PlayScreenThisGame,
            &[QuickRow::Overlay]
        ),
        (9, 3)
    );
    let hidden = [QuickRow::Palette, QuickRow::Bezel, QuickRow::Overlay];
    assert_eq!(
        slot_ui::quick_window(
            slot_ui::Canvas::FRAMED,
            QuickRow::PlayScreenThisGame,
            &hidden
        ),
        (7, 3)
    );
}

#[test]
fn a_scroll_bar_shows_only_on_a_page_with_rows_out_of_sight() {
    let top = slot_ui::quick_scroll(
        slot_ui::Canvas::FRAMED,
        QuickRow::Shader,
        &[QuickRow::Overlay],
    )
    .expect("twelve rows in three");
    assert!(
        (top.thumb_y - top.y).abs() < 0.5,
        "the thumb is not at the top"
    );
    assert!(
        (top.thumb_h - top.h / 12.0).abs() < 0.5,
        "the thumb is not one row of twelve"
    );
    let end = slot_ui::quick_scroll(
        slot_ui::Canvas::FRAMED,
        QuickRow::PlayScreenThisGame,
        &[QuickRow::Overlay],
    )
    .expect("twelve rows in three");
    assert!(
        (end.thumb_y + end.thumb_h - (end.y + end.h)).abs() < 0.5,
        "the thumb is not at the bottom"
    );
    assert!(
        slot_ui::quick_scroll(
            slot_ui::Canvas::FRAMED,
            QuickRow::Shader,
            &[QuickRow::Palette, QuickRow::Bezel, QuickRow::Overlay]
        )
        .is_some(),
        "ten rows in three still scroll"
    );
    assert!(
        slot_ui::quick_scroll(slot_ui::Canvas::FRAMED, QuickRow::Rumble, &[]).is_some(),
        "the Game page has eight rows since the SNES core row, and scrolls"
    );
    assert!(slot_ui::quick_scroll(slot_ui::Canvas::FRAMED, QuickRow::GameUp, &[]).is_some());
}

#[test]
fn the_thumb_reaches_the_bottom_only_on_the_last_row() {
    let rows = QuickRow::CONTROLS;
    let mut last_y = f32::MIN;
    for (i, row) in rows.iter().enumerate() {
        let bar = slot_ui::quick_scroll(slot_ui::Canvas::FRAMED, *row, &[])
            .expect("the controls page scrolls");
        let at_bottom = (bar.thumb_y + bar.thumb_h - (bar.y + bar.h)).abs() < 0.5;
        assert_eq!(at_bottom, i == rows.len() - 1, "{row:?} at {i}");
        assert!(bar.thumb_y > last_y, "{row:?}: the thumb did not move down");
        last_y = bar.thumb_y;
    }
}

#[test]
fn screen_opens_a_page_per_console_and_each_backs_out_to_its_console() {
    assert_eq!(QuickRow::Screen.child(), Some(QuickRow::ScreenGeneral));
    assert_eq!(QuickRow::ScreenGeneral.child(), Some(QuickRow::Brightness));
    assert!(QuickRow::ScreenGeneral.opens());
    assert!(QuickRow::ScreenGeneral.centred());
    assert!(!QuickRow::Brightness.centred());
    assert!(!QuickRow::Brightness.opens());
    for (console, page) in [
        (QuickRow::ScreenGeneral, &QuickRow::SCREEN_GENERAL[..]),
        (QuickRow::ScreenGba, &QuickRow::SCREEN_GBA[..]),
        (QuickRow::ScreenGbc, &QuickRow::SCREEN_GBC[..]),
        (QuickRow::ScreenGb, &QuickRow::SCREEN_GB[..]),
    ] {
        assert_eq!(console.parent(), Some(QuickRow::Screen));
        assert_eq!(console.child(), Some(page[0]));
        for &row in page {
            assert_eq!(row.parent(), Some(console), "{row:?}");
        }
    }
    assert!(QuickRow::ScreenGb.centred());
    assert!(!QuickRow::GbShader.centred());
}

#[test]
fn screen_rows_in_game_sit_in_a_panel_at_the_bottom() {
    let hidden = [QuickRow::Palette];
    let shader = slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::Shader, &hidden);
    let bezel = slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::Bezel, &hidden);
    assert_eq!(bezel - shader, slot_ui::QUICK_PITCH);
    assert!(
        shader > slot_ui::OUT_H as f32 / 2.0,
        "the panel starts at {shader}, covering more than three rows of the game"
    );
    assert!(slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::FastForward, &[]) < shader);
}

#[test]
fn the_wallpaper_tint_reads_as_how_much_it_darkens() {
    assert_eq!(
        [QuickValue::Low, QuickValue::Medium, QuickValue::High].map(QuickValue::text),
        ["25%", "45%", "65%"]
    );
}

#[test]
fn show_titles_sits_under_recents_on_the_general_page() {
    let at = |r: QuickRow| QuickRow::GENERAL.iter().position(|g| *g == r);
    assert_eq!(
        at(QuickRow::ShowTitles),
        at(QuickRow::Recents).map(|i| i + 1)
    );
    assert_eq!(QuickRow::ShowTitles.parent(), Some(QuickRow::General));
}

#[test]
fn the_battery_display_sits_above_the_rows_of_the_game_and_the_two_checks_on_the_system_page() {
    let at = |r: QuickRow| QuickRow::SYSTEM.iter().position(|g| *g == r);
    assert_eq!(
        [
            QuickRow::GameNotes,
            QuickRow::ShelfDescription,
            QuickRow::GameBox,
            QuickRow::GamePreview,
            QuickRow::GameGuide,
            QuickRow::GameBooklet,
            QuickRow::KeptCopies,
            QuickRow::CheckGames,
            QuickRow::CheckUpdates
        ]
        .map(at),
        [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|down| at(QuickRow::BatteryDisplay).map(|i| i + down))
    );
    assert_eq!(QuickRow::BatteryDisplay.label(), "Battery Display");
    assert_eq!(QuickRow::BatteryDisplay.parent(), Some(QuickRow::System));
    assert!(!QuickRow::BatteryDisplay.opens());
    assert_eq!(
        [QuickValue::Both, QuickValue::Icon, QuickValue::Percentage].map(QuickValue::text),
        ["Both", "Icon", "Percentage"]
    );
}

#[test]
fn system_holds_wifi_the_clock_lid_power_off_updates_and_about() {
    assert_eq!(QuickRow::MAIN[QuickRow::MAIN.len() - 2..], [QuickRow::System, QuickRow::TurnOffMusic]);
    assert!(!QuickRow::MAIN.contains(&QuickRow::About));
    assert_eq!(QuickRow::System.child(), Some(QuickRow::Wifi));
    for row in QuickRow::SYSTEM {
        assert_eq!(row.parent(), Some(QuickRow::System), "{row:?}");
        assert!(!QuickRow::GENERAL.contains(&row), "{row:?}");
    }
    let at = |r: QuickRow| QuickRow::SYSTEM.iter().position(|g| *g == r);
    assert_eq!(
        at(QuickRow::Nickname),
        at(QuickRow::DateTime).map(|i| i + 1)
    );
    assert_eq!(QuickRow::SYSTEM.last(), Some(&QuickRow::About));
    assert_eq!(QuickRow::Nickname.parent(), Some(QuickRow::System));
    assert!(!QuickRow::NETWORK.contains(&QuickRow::Nickname));
    assert_eq!(QuickRow::WifiPower.parent(), Some(QuickRow::Wifi));
    assert_eq!(QuickRow::CheckUpdates.parent(), Some(QuickRow::System));
    assert!(!QuickRow::BatteryDisplay.opens());
    assert_eq!(
        [QuickValue::Both, QuickValue::Icon, QuickValue::Percentage].map(QuickValue::text),
        ["Both", "Icon", "Percentage"]
    );
}

#[test]
fn fetch_legends_are_built_like_the_other_prompts() {
    let ink = [240, 240, 232];
    let [cancel, pick, start] = slot_ui::fetch_choice_legends(ink);
    let [want_cancel, want_start] = slot_ui::prompt_legends(ink, "Cancel", "Start");
    assert_eq!((cancel.w, cancel.h), (want_cancel.w, want_cancel.h));
    assert_eq!(cancel.rgba, want_cancel.rgba);
    assert_eq!(start.rgba, want_start.rgba, "A starts the fetch and says so");
    assert_eq!(pick.h, cancel.h);
    let [want_stop, _] = slot_ui::prompt_legends(ink, "Stop", "Start");
    assert_eq!(slot_ui::fetch_legends(ink).rgba, want_stop.rgba);
}

#[test]
fn fetch_art_sits_below_romm_on_the_tools_page() {
    assert!(!slot_ui::QuickRow::NETWORK.contains(&slot_ui::QuickRow::CheckUpdates));
    assert_eq!(slot_ui::QuickRow::NETWORK[3], slot_ui::QuickRow::FetchArt);
    assert_eq!(slot_ui::QuickRow::FetchArt.label(), "Fetch Missing Art");
    assert!(slot_ui::QuickRow::FetchArt.opens());
}

#[test]
fn the_tools_page_is_centred_like_the_screen_page() {
    for row in slot_ui::QuickRow::NETWORK {
        assert!(row.centred(), "{row:?}");
    }
    assert!(!slot_ui::QuickRow::RommProtocol.centred());
}

#[test]
fn skip_keeps_its_button_on_the_outer_edge() {
    let ink = [240, 240, 232];
    let [_, want] = slot_ui::prompt_legends(ink, "No", "Skip");
    assert_eq!(slot_ui::fetch_skip_legend(ink).w, want.w);
}

#[test]
fn server_sits_first_on_the_tools_page() {
    assert_eq!(QuickRow::NETWORK[0], QuickRow::Server);
    assert_eq!(QuickRow::Network.child(), Some(QuickRow::Server));
    assert!(!QuickRow::MAIN.contains(&QuickRow::Server));
    assert_eq!(QuickRow::Server.parent(), Some(QuickRow::Network));
    assert_eq!(QuickRow::MAIN.len(), 8);
    assert_eq!(QuickRow::NETWORK.len(), tools_labels().len());
    assert_eq!(QuickRow::Server.label(), "Gamebit");
    assert!(QuickRow::Server.opens());
    assert!(QuickRow::Server.page() == QuickRow::NETWORK);
    assert!(QuickRow::ALL.contains(&QuickRow::Server));
    assert_eq!(QuickRow::ALL[QuickRow::Server.index()], QuickRow::Server);
}

#[test]
fn the_wifi_row_holds_its_place_when_the_tools_page_hides() {
    let all = slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::WifiPower, &[]);
    let off: Vec<QuickRow> = QuickRow::NETWORK.to_vec();
    assert_eq!(
        slot_ui::quick_row_top(slot_ui::Canvas::FRAMED, QuickRow::WifiPower, &off),
        all
    );
    assert_eq!(
        slot_ui::quick_row_top(
            slot_ui::Canvas::FRAMED,
            QuickRow::WifiPower,
            &[QuickRow::Server]
        ),
        all
    );
}

#[test]
fn the_romm_page_holds_both_sets_in_row_order() {
    assert_eq!(QuickRow::ROMM[..5], QuickRow::ROMM_SETUP);
    assert_eq!(QuickRow::ROMM[5..], QuickRow::ROMM_PAIRED);
    assert_eq!(QuickRow::RommProtocol.parent(), Some(QuickRow::Romm));
    for row in QuickRow::ROMM {
        assert!(row.page() == QuickRow::ROMM);
        assert_eq!(QuickRow::ALL[row.index()], row);
    }
    assert_eq!(QuickRow::ALL[QuickRow::Romm.index()], QuickRow::Romm);
}

#[test]
fn collections_sits_after_shelf_in_controls() {
    assert_eq!(
        QuickRow::CONTROL_PAGES,
        [
            QuickRow::ControlsShelf,
            QuickRow::ControlsCollections,
            QuickRow::Shortcuts,
            QuickRow::ControlsInGame,
        ]
    );
    assert_eq!(QuickRow::ControlsCollections.label(), "Collections");
    assert_eq!(
        QuickRow::ControlsCollections.child(),
        Some(QuickRow::CollPrev)
    );
    assert_eq!(
        QuickRow::CollNext.parent(),
        Some(QuickRow::ControlsCollections)
    );
}

#[test]
fn the_collections_page_lists_previous_and_next() {
    let labels: Vec<&str> = QuickRow::COLLECTION_KEYS
        .iter()
        .map(|r| r.label())
        .collect();
    assert_eq!(labels, ["Previous", "Next"]);
    assert_eq!(QuickRow::CollNext.page(), &QuickRow::COLLECTION_KEYS[..]);
}

#[test]
fn a_taller_canvas_shows_more_rows_at_the_same_height() {
    let short = slot_ui::visible_rows(slot_ui::Canvas { w: 720.0, h: 480.0 });
    let tall = slot_ui::visible_rows(slot_ui::Canvas { w: 720.0, h: 720.0 });
    let ds = slot_ui::visible_rows(slot_ui::Canvas {
        w: 1024.0,
        h: 768.0,
    });
    assert_eq!(short, slot_ui::QUICK_VISIBLE);
    assert!(tall > short && ds > tall, "{short} {tall} {ds}");
}

fn tools_labels() -> Vec<&'static str> {
    let mut labels = vec!["Gamebit", "RomM", "RetroAchievements", "Fetch Missing Art", "Replace All Art", "Sync"];
    if cfg!(feature = "nds") {
        labels.push("Fetch Box Art");
    }
    labels.push("NAS copy");
    labels
}

#[test]
fn every_row_sits_in_all_at_its_own_index() {
    for (i, row) in QuickRow::ALL.iter().enumerate() {
        assert_eq!(
            row.index(),
            i,
            "{row:?} is declared out of step with QuickRow::ALL, so it would draw another row's label"
        );
    }
}

#[test]
fn every_row_sits_in_all_at_its_own_index_so_its_label_is_its_own() {
    for (i, row) in QuickRow::ALL.into_iter().enumerate() {
        assert_eq!(row.index(), i, "{row:?} is out of place in QuickRow::ALL");
    }
}
