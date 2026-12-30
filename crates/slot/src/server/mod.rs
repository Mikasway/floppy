mod about;
mod bag;
mod batch_games;
mod carts;
mod collections;
mod copies;
mod covers;
mod diagnostic;
mod files;
mod follow;
mod followed;
mod themes;
mod game_settings;
mod games;
mod gate;
mod http;
mod named;
mod nas;
mod net;
mod overwrite;
pub(crate) mod paths;
mod pictures;
mod ports;
mod readable_formats;
mod refs;
mod reserved;
mod session;
pub(crate) mod space;
mod states;
mod systems;
mod transfer;
mod year_review;

pub use carts::render_once;
pub use files::{move_path, rename_via_temp};
pub use games::sweep_names;
pub use http::{generate_pin, parse_target, Body, Handler, Reply, Request, Server};
pub use net::{
    announcement, answer, claims, conflicts, heard, mdns_off, model_name, names, probe, respond,
    wifi_ip, Heard, Responder,
};
pub use paths::{card_name, resolve, Refused};
pub use session::{ServerNet, ServerPaper, ServerSession, NO_WIFI, SERVER_FAILED};
pub use space::{Measure, Space, RESERVE};
pub use transfer::TEMP_DIR as UPLOADS_DIR;
#[cfg(test)]
pub(crate) use bag::{mark_applied, CONFIG_FILES as BAG_CONFIG_FILES};
pub(crate) use bag::bag_save_path;
pub(crate) use bag::{applied, clear_applied, keep_card_keys, saves_held};
pub(crate) use gate::{Access, Gate};
pub(crate) use followed::{follow as follow_lists, forget as forget_followed};
pub(crate) use named::take as collections_named;
pub(crate) use overwrite::{keep_first, not_copied, MAX as COPY_MAX};

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use qrcode::{EcLevel, QrCode, Version};

pub const PORTS: [u16; 2] = [80, 2003];

/// The file `names` leads to from the root of the card, an error when it is out of it.
pub(crate) fn on_card(root: &Path, names: &[&str]) -> std::io::Result<PathBuf> {
    games::at(root, names).map_err(|r| std::io::Error::other(r.message))
}

pub fn route(root: &Path, req: Request) -> Reply {
    route_with(root, req, space::space)
}

pub fn route_with(root: &Path, req: Request, measure: Measure) -> Reply {
    if req.path.first().map(String::as_str) != Some("api") {
        // No other site may show the page in a frame and have it clicked unseen.
        return static_page(root, &req).with_header("X-Frame-Options", "DENY");
    }
    match req.path.get(1).map(String::as_str) {
        Some("fs") => files::fs(root, req, measure),
        Some("tags") => games::tags(req),
        Some("collections") => collections::serve(root, req, measure),
        Some("game-batch") => batch_games::serve(root, req, measure),
        Some("games") => games::games(root, req, measure),
        Some("bag") => bag::bag(root, req, measure),
        Some("readable-formats") => readable_formats::serve(root, &req),
        Some("year-review") => year_review::serve(root, &req),
        Some("nas") => nas::serve(root, req),
        Some("themes") => themes::serve(root, req),
        Some("diagnostic") => diagnostic::download(root, &req, measure),
        Some(name) if files::folder(name).is_some() => files::resource(root, req, measure),
        _ => Reply::error(404, "not found"),
    }
}

/// Removes what a server that ended, or never did, left behind: unfinished uploads and bags.
pub fn sweep_uploads(root: &Path) {
    transfer::sweep(root);
    bag::sweep(root);
}

fn web_file(root: &Path, segments: &[String]) -> Option<PathBuf> {
    let base = root.join("System").join("web").canonicalize().ok()?;
    let mut out = base.clone();
    for s in segments {
        if s.is_empty() || s.starts_with('.') || s.contains(['/', '\\', '\0']) {
            return None;
        }
        out.push(s);
    }
    let full = out.canonicalize().ok()?;
    (full.starts_with(&base) && full.is_file()).then_some(full)
}

const PAGE_ROUTES: [&str; 5] = ["dashboard", "platform", "browse", "tools", "view"];

fn static_page(root: &Path, req: &Request) -> Reply {
    if req.method != "GET" && req.method != "HEAD" {
        return Reply::error(405, "method not allowed");
    }
    if req
        .path
        .iter()
        .any(|s| s == ".." || s.contains(['/', '\\', '\0']))
    {
        return Reply::error(403, "forbidden");
    }
    if let Some(file) = web_file(root, &req.path) {
        return Reply::file(file);
    }
    let routed = req
        .path
        .first()
        .is_none_or(|first| PAGE_ROUTES.contains(&first.as_str()));
    if routed {
        if let Some(index) = web_file(root, &["index.html".to_string()]) {
            return Reply::file(index);
        }
    }
    Reply::error(404, "not found")
}

pub fn shown_address(host: &str, port: u16) -> String {
    if port == 80 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

pub fn qr_url(ip: Ipv4Addr, port: u16, pin: &str) -> String {
    format!("http://{}/?pin={pin}", shown_address(&ip.to_string(), port))
}

pub fn qr_modules(url: &str) -> Option<Vec<Vec<bool>>> {
    let code = QrCode::with_version(url.as_bytes(), Version::Normal(3), EcLevel::M).ok()?;
    let width = code.width();
    Some(
        code.to_colors()
            .chunks(width)
            .map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect())
            .collect(),
    )
}
