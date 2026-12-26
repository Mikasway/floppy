macro_rules! eprintln {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

pub mod achievement_faces;
pub mod achievements;
pub mod alarm_face;
pub mod app;
#[cfg(target_os = "linux")]
pub mod watchdog;
pub mod art;
pub mod audio;
pub mod auto_collection_faces;
pub mod auto_collections;
pub mod series_header_faces;
pub mod backup_purge;
mod bag_reload;
pub mod baseos;
pub mod bezel;
pub mod ble;
pub mod boot_time;
pub mod bootlogo;
pub mod box_art;
pub mod build_info;
pub mod cable;
pub mod card_here;
pub mod card_log;
pub mod failing_names;
mod cart_build;
pub mod cart_faces;
#[cfg(test)]
mod broken_palette_tests;
#[cfg(test)]
mod cart_workers_tests;
pub mod copies_screen;
pub mod copies_screen_face;
pub mod core;
pub mod core_picker;
pub mod cpu_boost;
#[cfg(unix)]
pub mod crash;
#[cfg(not(unix))]
pub mod crash {
    pub fn install() {}
}
pub mod diagnostic;
pub mod diagnostic_mask;
pub mod drc;
pub mod ds_view;
pub mod editing;
pub mod empty_shelf;
pub mod emu;
pub mod face_builder;
pub mod fetch_art;
pub mod fetch_faces;
#[cfg(feature = "nds")]
pub mod file_save;
pub mod frames;
pub mod frontend;
pub mod held_saves;
pub mod habit_line;
mod habits;
pub mod in_game_rows;
pub mod input;
pub mod invite;
pub mod invite_card;
pub mod invite_find;
pub mod kid;
pub mod kid_prompt;
pub mod prompt_faces;
pub mod label_cache;
pub mod latency;
pub mod launch_notice_face;
pub mod link_art_builder;
pub mod link_kind;
pub mod link_net;
pub mod link_radio;
pub mod link_save;
pub mod link_screen;
pub mod link_start;
#[cfg(feature = "nds")]
pub mod melonds_state;
pub mod link_state;
pub mod loading_mark;
pub mod cheat_faces;
pub mod check_games;
pub mod check_games_faces;
pub mod network_faces;
pub mod networks;
pub mod notes;
pub mod booklet;
pub mod notes_faces;
pub mod outside_saves;
pub mod outside_time;
pub mod overlay;
pub mod own_saves;
pub mod pacer;
pub mod panel_turn;
pub mod patch;
pub mod persist;
pub mod play_clock;
pub mod port_handoff;
pub mod port_volume;
pub mod preempt;
pub mod prefetch;
pub mod print_scene;
pub mod psp_disc;
pub mod ra_signin;
pub mod resample;
pub mod rewind;
mod rng;
pub mod romm;
pub mod root;
pub mod rzip;
pub mod save_backup;
pub mod save_choice;
mod save_place;
pub mod save_shelter;
pub mod screen;
pub mod search;
pub mod search_faces;
pub mod search_finder;
pub mod server;
pub mod save_question;
pub mod save_question_face;
pub mod save_restore;
pub mod session;
pub mod session_start;
mod shelf_draw;
pub mod shot_loader;
pub mod shot_writer;
pub mod state_writer;
pub mod status_list;
pub mod studio;
pub mod studio_faces;
pub mod studio_view;
pub mod thumb;
pub mod unwrap_scene;
pub mod sync;
pub mod update;
pub mod update_trial;
pub mod video_mode;
mod game_screen;
pub mod wallpaper;
pub mod wifi;
