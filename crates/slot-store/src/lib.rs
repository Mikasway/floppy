macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

mod about;
mod ambience;
mod thumbs;
mod visibility;
pub use visibility::{Visibility, VISIBILITY_FILE};
pub mod archive;
mod arrivals;
mod atomic;
mod before_load;
mod before_return;
pub use before_return::{keep_before_return, RETURNS};
mod bindings;
mod button_names;
mod card_check;
mod card_photo;
pub mod cart_form;
pub mod cart_shell;
mod cheats;
mod collections;
mod config;
mod core;
mod find;
mod game_lists;
mod game_status;
pub mod gb;
mod box_save;
pub use box_save::{BoxSave, PartyMember};
mod gb_palette;
mod gba;
mod booklet;
mod box_pictures;
mod previews;
mod guide_chapters;
mod guides;
pub mod header_index;
pub mod ini;
mod duplicates;
mod library_check;
mod m3u;
mod moment;
pub mod music;
mod neo_geo;
mod neo_geo_names;
mod notes;
#[cfg(feature = "nds")]
mod nds_header;
pub mod overlay;
pub mod plain_file;
mod platform;
mod play_log;
mod port;
mod protect;
mod ring;
mod scan;
mod sheet_repair;
mod shelf_order;
mod shelf_view;
mod shots;
mod slot_state;
mod stamp;
mod title_words;
mod zone;

pub use atomic::{atomic_copy, atomic_write, sweep_temps, sync_dir, sync_fs, FsWatch};
pub use bindings::{
    read_carousel, read_controls, read_shortcuts, write_carousel, write_controls, write_shortcuts,
    Binding, CarouselAction, CarouselKeys, Controls, Device, GameButton, Modifier, Shortcut,
    ShortcutKeys, COLLECTION_ACTIONS, SHELF_ACTIONS,
};
pub use ambience::{MenuColors, SOUND_MAX};
pub use about::{clean_about, find_about, read_about, ABOUT_DIR, ABOUT_MAX};
pub use cheats::{
    cheat_path, enabled_codes, find_cheats, format_cheats, merge_cheats, option_cheat_list,
    option_key, parse_cheats, read_cheats, write_cheats, Cheat, CHEATS_DIR, OPTION_CHEAT,
};
pub use collections::{
    collection_name_ok, delete_collection, follow_collections, import_collection, make_collection, make_empty_collection, move_in_collection, preview_collection_import, CollectionImport,
    put_in_collection, read_collection, read_collections, rename_collection, set_collection_cover, Beside, Collection, NotMade, COLLECTIONS_DIR, COLLECTIONS_MAX, COLLECTION_BYTES_MAX,
    COLLECTION_LETTERS, COLLECTION_LINES_MAX, OLD_FINISHED,
};
pub use card_check::{check_card, CardCheck, CardReport, Fault, Problem};
pub use duplicates::duplicates;
pub use notes::{add_note, change_note, hold_notes, note_file, read_notes, NOTES_DIR, NOTES_MAX};
pub use title_words::order_key;
pub use library_check::{bios_inventory, check_game, launch_blockers, BiosRequirement, Blocker, BIOS_DIR};
mod game_language;
pub use game_language::{game_language, set_game_language, GameLanguage};
pub use neo_geo::{
    fbneo_cheat_ini, fbneo_neogeo_mode, geolith_region, geolith_system, neo_geo_bioses,
    neo_geo_choice, set_neo_geo_choice, usable_bios, NeoGeoBios, NeoGeoBioses, NeoGeoRegion,
};
pub use neo_geo_names::name_on_card;
pub use card_photo::{card_photo, is_card_photo, CARD_PHOTO_SUFFIX};
pub use cart_form::{form_of, with_form, CartForm, CART_FORM_FILE};
pub use cart_shell::{Outline, ShellChoice, ShellFinish, CART_SHELL_FILE, LABELS_SHELL_FILE};
pub use config::{move_config, CONFIG_DIR};
pub use core::{
    core_for_platform, default_snes_core, read_selected_cores, set_default_snes_core,
    write_selected_core, Core, SELECTED_CORE_FILE,
};
pub use find::Index as TitleIndex;
pub use game_lists::follow_game;
pub use gb_palette::{GbColors, GbPalette};
pub use thumbs::{best_match, cover_names, libretro_name, same_title_match, title_key};
pub use gba::{header_clean, header_code, header_title, header_title_code};
pub use booklet::{
    booklet_pages, find_booklet, read_booklet_spot, write_booklet_spot, BOOKLET_PAGES_MAX,
    BOOKLET_SPOTS_FILE,
};
pub use box_pictures::{box_front, box_pictures, BOXES_DIR, BOX_ENDINGS};
pub use previews::{previews, PREVIEWS_DIR, PREVIEW_ENDINGS, PREVIEW_SHOTS_MAX};
pub use guide_chapters::guide_chapters;
pub use guides::{
    decode_guide, find_guide, read_guide, read_guide_spot, write_guide_spot, GuideSpot, GUIDES_DIR,
    GUIDE_MAX, GUIDE_SPOTS_FILE,
};
#[cfg(feature = "nds")]
pub use nds_header::{read_banner, NdsBanner};
pub use overlay::{overlay_entries, OverlayEntry, OverlayPart};
pub use platform::Platform;
pub use arrivals::{Arrival, Arrivals};
pub use game_status::{GameStatus, GameStatuses};
pub use play_log::{play_date, PlayLog, Played, Turn};
mod annual_review;
pub use annual_review::{review_year, AnnualFinish, AnnualReview, AnnualTime};
pub use port::id_of as port_id;
pub use moment::Moment;
pub use protect::PROTECTED_MAX;
pub use ring::{is_stamp, StateEntry, StateRing, RING_MAX};
pub use scan::{
    clean_label, initial, is_hidden, label_tags, listing, scan, scan_platform, settle, sort_key,
    Cart, StoreError,
};
pub use sheet_repair::{plan_repair, repair, LineRepair, RepairEnd, SheetRepair};
pub use shelf_order::order;
pub use shelf_view::{ShelfView, ShelfViews};
pub use shots::{shot_stamp, ShotDir, ShotEntry, SCREENSHOTS_DIR};
pub use slot_state::{
    bezel_for_scale, bezel_scale, known_slot_state, legacy_turbo_off, list_bytes, list_line,
    read_slot_state,
    write_slot_state, Appearance, BatteryDisplay, BezelPick, Blending, KidMode, Language, Recent,
    Scale, Shader, ShelfMode, ShelfSort, SlotState, UnreadLists,
    Stretch, WallpaperPick, WallpaperTint, BLUE_LIGHT_MAX, BRIGHTNESS_MAX, CONTRAST_MAX, DIM_MAX,
    FF_SPEEDS, FF_SPEED_DEFAULT, KID_GAMES, KID_SHELF_ALL, KID_SHELF_PICKED, LID_OFF_MIN, LIST_MAX, RECENTS_MAX, SATURATION_MAX,
    VOLUME_MAX,
};
pub use stamp::{
    civil_from_days, days_from_civil, days_in_month, format_stamp, parse_stamp, stamp_now,
};
pub use zone::Zone;
