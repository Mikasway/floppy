mod achievements;
pub mod tone;
mod art;
pub mod i18n;
mod i18n_fr;
pub use empty_shelf::{draw_empty_shelf, empty_shelf_face, empty_shelf_line};
pub use art::{
    collection_cover, cover, cover_bytes, decodable, decode_png_bytes, sound_palette, upright, MAX_PICTURE_BYTES,
};
mod lanczos;
pub use lanczos::{cover_lanczos, label_cover};
mod bitmaps;
mod booklet;
mod save_summary;
mod button_sheet;
pub use button_sheet::{button_sheet_faces, sheet_rows, SheetRow, SHEET_PITCH, SHEET_TOP};
pub use booklet::{
    booklet_case_legends, booklet_help_face, booklet_legends, booklet_room, missing_box_face,
    Booklet, BookletFaces, BookletKind, PageFace, PageWanted,
    BOOKLET_HELP_TITLE, BOOKLET_SIDE, BOOKLET_ZOOM_MAX, BOX_HELP_TITLE,
    PREVIEW_HELP_TITLE,
};
pub use bitmaps::{
    link_port, link_port_light,
    slot_back_light, slot_back, slot_front_light, slot_front,
    slot_plugged_light, slot_plugged,
    board_size, Mould, SLOT_H, SLOT_W,
};
mod backdrop;
mod barcode;
mod bare_bar;
pub use bare_bar::draw_bare_bar;
mod battery;
mod big_socket;
mod board;
#[cfg(feature = "nds")]
mod box_screen;
mod card_photo;
mod cart;
mod cd_case;
mod crystal_case;
mod console;
mod console_slot;
pub use console_slot::ConsoleSlot;
pub use console::{
    umd_face, DISC_H, DISC_W, UMD_H, UMD_LABEL_H, UMD_LABEL_W, UMD_LABEL_X, UMD_LABEL_Y, UMD_W,
};
mod home;
mod form_label;
pub use form_label::{flatten, ground_of, whole_cover_bytes, whole_rgba};
pub use home::{home_mould_of, home_pick, home_pick_labelled, HomeMould, HOME_CART_W};
mod clock;
mod draw;
mod edit_text;
mod engraved;
mod empty_shelf;
mod footer;
mod guide;
mod guide_pad;
mod hud;
mod icon;
mod keyboard;
mod hollow;
mod note_face;
pub use note_face::{note_face, NOTE_WIDEST};
pub use hollow::quick_hollow_face;
mod label_anchor;
mod label_shape;
pub use label_shape::forget_label_dims;
mod link_art;
mod network_menu;
mod result_row;
mod list_parts;
mod message_frame;
pub mod music;
mod check_list;
pub use check_list::{check_box_face, CheckLine, CheckList, CHECK_BOX_X, CHECK_COUNT_EDGE, CHECK_LABEL_X};
mod opening;
pub use opening::{
    board_opening, board_rest_boxed, fit_in, lid_opening, lid_rest_boxed, opens_upward,
};
mod plate;
mod polaroids;
mod power_menu;
mod quick_menu;
mod rebuild;
pub mod readable;
mod receipt;
mod refusal;
mod shelf_emblem;
pub use shelf_emblem::Emblem;
mod shelf_header;
pub use shelf_header::{
    draw_shelf_header, shelf_header_face, shelf_header_name,
    shelf_header_rect, shelf_header_room,
    HEADER_H,
};
mod shelf;
mod shelf_list;
mod shelf_size;
mod shelf_words;
pub use shelf_size::{foot_y, shelf_scale};
pub use shelf_words::{words_foot, words_over_games};
mod shelf_grid;
mod collection_wall;
mod collection_crate;
mod crate_floor;
mod crate_games;
mod crate_poster;
mod crate_sprite;
mod few_colours;
mod pixel_sheet;
pub use collection_crate::{
    crate_back_face, crate_front_face, crate_halo_face, wall_tint, WallFront, WallHalo, WallKind,
};
pub use collection_wall::{draw_wall, poster_rect, WallPlan, WallTile, CRATE_GAMES};
pub use crate_floor::crate_floor_face;
pub use crate_games::{crate_games, CrateGame, GameShape};
pub use crate_poster::crate_poster_face;
pub use crate_sprite::crate_sprite;
mod shell;
mod shot_viewer;
mod silhouette;
mod slot_chrome;
mod album_legend;
mod album_title;
mod protect_tag;
pub use album_title::{album_title_face, ALBUM_TITLE_H};
pub use protect_tag::{draw_protect_tag, protect_tag_face};
pub use album_legend::{album_legend_face, draw_album_legends, undo_legend_face};
mod legend_row;
pub use legend_row::{draw_bar_legends, draw_legends, LEGEND_MARGIN};
mod core_name;
pub use core_name::{core_name_face, CorePart};
#[cfg(feature = "nds")]
pub use box_screen::BoxScreen;
pub mod hand;
pub mod house_label;
pub mod hue;
pub mod lettering;
mod launch_notice;
pub use launch_notice::{
    launch_notice_box, launch_notice_face, launch_notice_ink_width, launch_notice_lines,
    launch_notice_rect, LaunchNotice, NOTICE_HOLD_MS, NOTICE_W,
};
pub mod liner;
pub mod palette;
mod pixel_brand;
mod pixel_icon;
pub use slot_store::plain_file;
mod sticker;
mod pixel_sticker;
pub mod sticker_curl;
pub mod text;
mod toast;
mod umd_disc;

pub use achievements::{
    achievement_badge_face, draw_trophy_gauge, draw_unlock_popup, sheet_header_face,
    sheet_mark_face, trophy_badge_face, trophy_gauge_face, trophy_gauge_rect,
    unlock_popup_face, AchievementSheet, SheetLine, TrophyLook, BADGE_PX, SPARKLE_FRAMES, POPUP_BADGE_PX,
};
pub use art::decode as decode_png;
pub use backdrop::{
    bezel_face, blur_background, blur_background_at, default_background, default_background_at,
    default_game_bezel_face, draw_backdrop, draw_ground, game_bezel_face, reference_ground_covers,
    wallpaper_face, BezelArt, FLOPPY_WALLPAPER_PNG, PIXEL_WALLPAPERS, RETRO_PALETTES, SLOT_BLUR_WALLPAPER_PNG, SLOT_WALLPAPER_PNG,
};
pub use barcode::{code39, CODE39_NARROW, CODE39_WIDE};
pub use battery::{
    battery_low, cells_lit, draw_gauge, draw_low_badge, low_badge_lit, Gauge, ART_PX, BOLT_PX, CELLS,
    GAUGE_H, GAUGE_W, LOW_BADGE_BLINK_MS, LOW_BADGE_H, LOW_BADGE_PERCENT, LOW_BADGE_W, WALL,
};
#[cfg(feature = "nds")]
pub use bitmaps::{
    ds_cart_mask, DS_CART_H, DS_CART_W,
};
pub use board::{
    bare_board_face, baseos_cart_face, board_at, board_face, board_from, board_from_card, CARD_SEATS,
    board_from_shaped,
    board_in, board_x, board_zoom, chip_face, console_rom, console_seats, chip_face_text, chip_shadow_face, gb_chip_face,
    gb_socket_face, grown, lid_at, lid_from, lid_from_boxed, lid_from_shaped, lift_of, on_board,
    padded,
    rom_marking, rom_marking_face, seats, shelf_cart, shelf_cart_at, shelf_cart_boxed,
    shelf_cart_shaped, slide_of,
    socket_face, socket_face_text, update_cart_face, update_cart_ink, baseos_cart_ink, Placed, Seats, BOARD_H, BOARD_W, BOARD_Y,
    CHIP_H, CHIP_TIP, CHIP_U, CHIP_V, CHIP_W, FINGERS, FINGER_H, FINGER_Y, GBA_SEATS, HOP_LIFT,
    LID_TURN, ROM_H, ROM_W, ROM_X, ROM_Y, SHADOW_H, SHADOW_W, SLIDE_SHARE, SLIDE_UP, SOCKET_H,
    SOCKET_U, SOCKET_V, SOCKET_W, TURN_PAD,
};
pub use cart::{
    label_art_fits, label_art_from,
    bare_face, board_interior, cart_backing, cart_box, cart_face, cart_face_fitted, cart_face_with, cart_interior, cart_shadow,
    clean_label, folder_gb_shell, gb_cart_shadow, gb_shell_of, hand_reveal, is_clear, label_colour,
    label_geometry, label_panel, label_size, label_tags, label_text, neutral_shell, seated_box, shelf_shape,
    shows_interior, text_label, writes_by_hand, CartFace, HandReveal, CART_H, CART_W, GBC_LABEL_H,
    GBC_LABEL_W, GBC_LABEL_X, GBC_LABEL_Y, GB_CART_H, GB_CART_W, GB_LABEL_H, GB_LABEL_W,
    GB_LABEL_X, GB_LABEL_Y, LABEL_H, LABEL_W, LABEL_WELL, LABEL_X, LABEL_Y,
};
#[cfg(feature = "nds")]
pub use cart::{DS_LABEL_H, DS_LABEL_W, DS_LABEL_X, DS_LABEL_Y};
pub use cd_case::{
    case_face, case_inside, case_pose, case_shadow, cd_print, disc_case, front_art, in_case, CasePose, CD,
    CASE_CD_HOME, CASE_EJECT_S, CASE_H, CASE_INSERT_S, CASE_W, CASE_WELL, FRONT,
};
pub use clock::{
    clock_label, date_time_text, hhmm, time_text, ClockFaceSet, ClockFaces, ClockPicker, ClockRow,
    ClockScreen, Part,
};
pub use draw::{Canvas, Draw, TexId, OUT_H, OUT_W};
pub use edit_text::heading_text_face;
pub use footer::{
    corners_room, draw_corners, draw_footer, draw_kid_icon, draw_wifi_icon, footer_y, kid_icon_by_clock, Printed,
    FOOTER_Y, KID_ICON_PX,
};
pub use guide::{
    cell, fitting_zoom, guide_help_face, mono_font, page_box, Guide, GuideGlyphs, GuideView,
    GUIDE_COLUMNS, GUIDE_HELP_HINT, GUIDE_HELP_TITLE, GUIDE_HINTS, GUIDE_ZOOMS, PAN_COLS,
};
pub use guide_pad::{
    draw_pad, draw_pictures_below, draw_text_below, pad_face, pad_hit, pad_keys, pad_lit, PadFaces,
    PadKey, PadState, PAD_WORDS,
};
pub use hud::{
    badge_at, ff_badge, footer_ink, low_badge_at, FfState, Hud, HudKind, LinkBadge, Millis, ALARM_BAND_H,
    HUD_ICON_PX, HUD_INK, HUD_MS, LINK_HOST_INK, LINK_JOIN_INK, PLATE, PLATE_H,
};
pub use icon::{badge_face, bolt_face, check_face, gold_ink, CHECK_INK, CHECK_SHADE, heart_face, icon_box, icon_face, warm_fonts, Badge, Icon};
pub use keyboard::{
    draw_keyboard, draw_keyboard_legends, key_rect, keyboard_cap_faces, keyboard_faces,
    keyboard_help_columns, keyboard_help_face, keyboard_text_face, Cap, KeyTex, Keyboard,
    KeyboardFaces, KeyboardTex, Layout, Shortcut, Special, Typed, KEYBOARD_HELP_TITLE,
    MAX_MASKED,
};
pub use link_art::{
    link_art, LinkArt, ADAPTER_BASE_X, ADAPTER_BASE_Y, ADAPTER_H, ADAPTER_W, ARCS, ARROW_H,
    ARROW_LEFT_X, ARROW_RIGHT_X, ARROW_W, ARROW_Y, CLICKS_H, CLICKS_W, CLICKS_X, CLICKS_Y, PLUG_H,
    PLUG_TIP_X, PLUG_W, PORT_H, PORT_W, PORT_Y,
};
pub use result_row::{result_room, result_row_face};
pub use network_menu::{
    bars_rect, lock_rect, net_bars_face, net_lock_face, net_row_top, net_window, pair_face,
    pair_text_width, wifi_face, NetFace, NetIcons, NetLine, NetworkList, PairScreen, PairSlot,
    PAIR_QR,
};
pub use plate::{
    hint_row, reason_face, title_face, title_line_face, title_over_reason_face, word_face, word_ink, word_width, hud_word, HUD_SCALE,
    Hint, UndoFace, CAP_GAP, HINT_EDGE, HINT_H, TITLE_H, TITLE_LINE_H, TITLE_W,
};
pub use polaroids::{
    draw_album_chrome, photo_face, photo_face_of, AlbumChrome, PhotoFace, Polaroids, DOT, DOTS_MAX, LEGEND,
    PHOTO_H, PHOTO_W,
};
pub use power_menu::{
    chosen_detail_face, chosen_heading_face, heading_face, heading_width, menu_detail_face, menu_face,
    menu_face_ink, PowerChoice, MENU_PAD,
};
pub use list_parts::LabelCuts;
pub use quick_menu::{
    capture_cancel_legend, clock_legend_faces, core_button_legends, delete_legends, draw_menu_ground,
    fetch_choice_legends, fetch_legends, fetch_skip_legend, leave_word, link_button_legends,
    picking_legend_faces, print_stop_legend, prompt_legends, quick_description_face,
    quick_label_face, quick_legend_faces, quick_name_face, quick_placeholder_face,
    quick_label_cuts, quick_list_label_cuts, quick_list_label_face, quick_name_cuts,
    quick_name_pointer_face, quick_pointer_face, quick_row_top, quick_row_top_at, quick_scroll, quick_value_cuts,
    quick_choice_face, quick_value_face,
    quick_warning_value_face, quick_window, repair_legends, reset_word, small_prompt_legends, studio_legend,
    update_legends, visible_rows, MenuGround, QuickMenu, QuickMenuFaces, QuickRow, QuickScroll,
    QuickValue, StudioGlyph, LEGEND_INK_MID, QUICK_EDGE, QUICK_LABEL_X, QUICK_PITCH, QUICK_VISIBLE,
};
mod save_list;
pub use save_list::{save_list_faces, SaveList, SaveRow, SAVE_ROWS};
mod save_question;
pub use save_question::{drawable, save_question_faces, SaveWords};
pub use rebuild::{headline_face, HEADLINE_PX, rebuild_count_face, rebuild_title_face, RebuildScreen};
pub use receipt::{receipt_blank, receipt_face, ReceiptText};
pub use refusal::Refusal;
pub use shelf_list::{
    list_side_x,
    chosen_row_faces, draw_shelf_list, list_cart_rect, list_mark_faces, shelf_list_rooms, shelf_list_window,
    shelf_row_face, ChosenRow, ShelfListFaces, LIST_ROWS,
};
pub use shelf_grid::{draw_shelf_grid, shelf_grid_beside, shelf_grid_step, shelf_grid_window};
pub use shelf::{
    box_size, repeat_gap, spring, turn_about, Shelf, CHECK_SCALE, HEART_INK, HEART_SCALE,
    REPEAT_DELAY_MS,
};
pub use shell::{
    gb_plastics, gb_table_shells, gba_plastics, gba_shell_for, indexed_shell,
    lookup_order_is_exact_then_family_then_default, shell_for, shell_presets, table_keys, Finish,
    Shell, DEFAULT_SHELL, DMG_SHELL, DUAL_MODE_SHELL, GB_CLEAR_SHELL,
};
pub use shot_viewer::{
    grid_cell, grid_rows_shown, thumbnail, ShotMode, ShotViewer, GRID_COLS, GRID_GAP, MAX_ZOOM,
    PAN_KEY, PAN_TAP, SHOT_HINTS, TICK_SCALE,
};
pub use silhouette::{gb_silhouette, silhouette, GbShell};
pub use message_frame::{
    draw_message_frame, draw_middle_frame, message_detail_face, message_title_face, FRAME_BORDER,
    FRAME_MARGIN, FRAME_PAD, FRAME_SIDE, TOP_FRAME_H, TOP_FRAME_Y,
};
pub use slot_chrome::{
    band_y, draw_empty_slot, draw_slot_back, draw_slot_front, draw_slot_title,
    draw_title_over_gauge, draw_title_over_reason,
    ease, edge, housing, opening, recess, seated_rect, slot_name_y, SlotChrome, ALERT_PX, LIP_H,
    MOUTH_H, MOUTH_W,
};
pub use pixel_sticker::{pixel_sticker_face, pixel_sticker_layout};
pub use sticker::{
    draw_sticker, ds_head_rows, ds_sticker_lines, head_rows,
    sticker_lines, sticker_rect, sticker_rect_sized, StickerFields, COPYRIGHT, CREDITS, DC,
    DS_CREDITS, DS_STICKER_H, DS_STICKER_W, HOME, MAKERS, ORIGIN, STICKER_H, STICKER_W,
};
pub use toast::{alarm_face, alarm_rect, toast_box, toast_face, toast_face_text, toast_rect, Toast};
