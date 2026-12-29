use std::fs;
use std::io;
use std::path::Path;

use serde_json::json;
use slot_store::{atomic_write, KidMode, MenuColors, Platform};

use super::{games, Reply, Request};
use crate::custom_theme::{self as theme, FrameError, MAX_FRAME};

const STATE_MAX: usize = 1024 * 1024;
const PALETTE_KEY: &str = "menu_colors";

pub(super) fn serve(root: &Path, mut req: Request) -> Reply {
    if !req.query.is_empty() {
        games::drain(&mut req);
        return Reply::error(400, "bad request");
    }

    // Gamebit is normally unavailable when locked. The route also checks the stored mode.
    let config = root.join("Config");
    let state_path = config.join("slot.state");
    let can_read = theme::directory_exists(&config).is_ok_and(|ok| ok)
        && theme::bytes(&state_path, STATE_MAX).is_ok();
    let state = can_read
        .then(|| slot_store::known_slot_state(root))
        .flatten();
    let Some(state) = state.filter(|s| s.kid_mode == KidMode::Off) else {
        games::drain(&mut req);
        return Reply::error(403, "themes unavailable");
    };

    let method = req.method.as_str();
    match (method, &req.path[2..]) {
        ("GET", []) => Reply::json(json!({
            "platforms": Platform::ALL.into_iter().filter(|&p| theme::supports(p))
                .map(|p| json!({"tag": p.dir_name(), "name": p.name()})).collect::<Vec<_>>(),
            "palette": state.menu_colors.key(),
            "maxFrameBytes": MAX_FRAME,
        })),
        ("POST", [kind, key]) if kind == "palette" => {
            if !req.body.is_empty() {
                games::drain(&mut req);
                return Reply::error(400, "bad request");
            }
            let Some(color) = MenuColors::parse(key) else {
                return Reply::error(400, "bad request");
            };
            saved(set_palette(root, color))
        }
        ("GET" | "POST" | "DELETE", [kind, tag]) if kind == "frame" => {
            let Some(platform) = theme::platform(tag) else {
                games::drain(&mut req);
                return Reply::error(404, "not found");
            };
            if method == "POST" {
                return upload(root, platform, req);
            }
            if method == "DELETE" {
                if !req.body.is_empty() {
                    games::drain(&mut req);
                    return Reply::error(400, "bad request");
                }
                return saved(set_frame(root, platform, None));
            }
            let _exclusive = crate::save_backup::exclusive();
            let file = theme::installed(root, platform)
                .filter(|path| theme::read_frame(path).is_some())
                .and_then(|path| fs::File::open(path).ok());
            match file {
                Some(file) => {
                    Reply::Opened(file, "image/png").with_header("Cache-Control", "no-store")
                }
                None => Reply::Empty(404),
            }
        }
        _ => {
            games::drain(&mut req);
            Reply::error(404, "not found")
        }
    }
}

fn upload(root: &Path, platform: Platform, mut req: Request) -> Reply {
    if req.body.len() > MAX_FRAME as u64 {
        games::drain(&mut req);
        return Reply::error(413, "frame too large");
    }
    let png = req
        .headers
        .get("content-type")
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("image/png"));
    if !png {
        games::drain(&mut req);
        return Reply::error(415, "expected PNG");
    }
    let Ok(bytes) = req.body.read_all(MAX_FRAME) else {
        return Reply::error(400, "incomplete body");
    };
    match theme::decode(&bytes) {
        Ok(_) => saved(set_frame(root, platform, Some(&bytes))),
        Err(FrameError::Size) => Reply::error(413, "frame too large"),
        Err(FrameError::Format) => Reply::error(415, "invalid PNG"),
        Err(FrameError::Dimensions) => Reply::error(422, "invalid frame dimensions"),
    }
}

fn saved(result: io::Result<()>) -> Reply {
    match result {
        Ok(()) => Reply::Empty(204),
        Err(e) => {
            eprintln!("slot: Gamebit themes: {e}");
            Reply::error(500, "the card could not store the file")
        }
    }
}

fn prepare(root: &Path) -> io::Result<()> {
    super::on_card(root, &["Config", theme::FOLDER])?;
    if !theme::directory_exists(&root.join("Config"))? {
        return Err(io::Error::other("configuration missing"));
    }
    let dir = theme::directory(root);
    if !theme::directory_exists(&dir)? {
        fs::create_dir(dir)?;
    }
    Ok(())
}

fn set_frame(root: &Path, platform: Platform, next: Option<&[u8]>) -> io::Result<()> {
    let _exclusive = crate::save_backup::exclusive();
    prepare(root)?;
    let path = theme::frame_path(root, platform);
    let last = theme::bytes(&path, MAX_FRAME)?;
    if last.as_deref() == next {
        return Ok(());
    }
    if let Some(last) = last {
        atomic_write(&path.with_extension("before.png"), &last)?;
    }
    if let Some(next) = next {
        return atomic_write(&path, next);
    }
    fs::remove_file(&path)?;
    slot_store::sync_dir(&path);
    Ok(())
}

fn set_palette(root: &Path, color: MenuColors) -> io::Result<()> {
    let _exclusive = crate::save_backup::exclusive();
    prepare(root)?;
    let path = root.join("Config").join("slot.state");
    let previous =
        theme::bytes(&path, STATE_MAX)?.ok_or_else(|| io::Error::other("configuration missing"))?;
    let old_text = std::str::from_utf8(&previous).map_err(io::Error::other)?;
    let mut next = String::new();
    for line in old_text.split_inclusive('\n') {
        if !line.starts_with("menu_colors=") {
            next.push_str(line);
        }
    }
    if color != MenuColors::Original {
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(PALETTE_KEY);
        next.push('=');
        next.push_str(color.key());
        next.push('\n');
    }
    if next.as_bytes() != &previous[..] {
        atomic_write(&theme::directory(root).join("slot.state.before"), &previous)?;
        atomic_write(&path, next.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn card() -> tempfile::TempDir {
        let card = tempfile::tempdir().unwrap();
        fs::create_dir(card.path().join("Config")).unwrap();
        slot_store::write_slot_state(card.path(), &slot_store::SlotState::default()).unwrap();
        card
    }

    fn call(root: &Path, method: &str, path: &[&str], mime: &str, body: Vec<u8>) -> Reply {
        crate::server::route(
            root,
            Request {
                method: method.into(),
                path: ["api", "themes"]
                    .into_iter()
                    .chain(path.iter().copied())
                    .map(str::to_owned)
                    .collect(),
                query: HashMap::new(),
                headers: HashMap::from([("content-type".into(), mime.into())]),
                body: super::super::Body::from_bytes(body),
                stop: Default::default(),
            },
        )
    }

    fn png(w: u32, h: u32, pixel: u8) -> Vec<u8> {
        let mut bytes = vec![];
        {
            let mut png = png::Encoder::new(&mut bytes, w, h);
            png.set_color(png::ColorType::Rgba);
            png.set_depth(png::BitDepth::Eight);
            png.write_header()
                .unwrap()
                .write_image_data(&vec![pixel; (w * h * 4) as usize])
                .unwrap();
        }
        bytes
    }

    #[test]
    fn png_upload_checks_type_size_and_dimensions_before_writing() {
        let card = card();
        let root = card.path();
        let upload = |mime, body| call(root, "POST", &["frame", "PS1"], mime, body);
        assert!(matches!(
            upload("image/jpeg", png(64, 64, 1)),
            Reply::Json(415, _)
        ));
        assert!(matches!(
            upload("image/png", vec![0; MAX_FRAME + 1]),
            Reply::Json(413, _)
        ));
        assert!(matches!(
            upload("image/png", png(63, 64, 1)),
            Reply::Json(422, _)
        ));
        assert!(matches!(
            upload("image/png", b"bad png".to_vec()),
            Reply::Json(415, _)
        ));
        assert!(!theme::frame_path(root, Platform::Ps1).exists());
        assert!(matches!(
            call(
                root,
                "POST",
                &["frame", "../PS1"],
                "image/png",
                png(64, 64, 1)
            ),
            Reply::Json(404, _)
        ));
    }

    #[test]
    fn replacement_and_restore_keep_a_copy_and_stay_per_console() {
        let card = card();
        let root = card.path();
        let a = png(64, 64, 1);
        let b = png(64, 64, 2);
        let req = |m, p, data| call(root, m, &["frame", p], "image/png", data);
        assert!(matches!(req("POST", "PS1", a.clone()), Reply::Empty(204)));
        assert!(matches!(req("POST", "PS1", b.clone()), Reply::Empty(204)));
        let live = theme::frame_path(root, Platform::Ps1);
        let backup = live.with_extension("before.png");
        assert_eq!(fs::read(&backup).unwrap(), a);
        assert_eq!(fs::read(&live).unwrap(), b);
        assert!(matches!(req("GET", "PS1", vec![]), Reply::Headed(_, _)));
        assert!(matches!(req("GET", "GBA", vec![]), Reply::Empty(404)));
        assert!(matches!(req("DELETE", "PS1", vec![]), Reply::Empty(204)));
        assert!(!live.exists());
        assert_eq!(fs::read(&backup).unwrap(), b);
    }

    #[test]
    fn corrupt_palette_and_frame_use_the_original() {
        let card = card();
        let root = card.path();
        let path = root.join("Config/slot.state");
        let before =
            fs::read_to_string(&path).unwrap() + "unrelated=keep me\nmenu_colors=invalid\n";
        fs::write(&path, &before).unwrap();
        assert_eq!(
            slot_store::read_slot_state(root).menu_colors,
            MenuColors::Original
        );
        prepare(root).unwrap();
        let bad = theme::frame_path(root, Platform::Gba);
        let mut corrupt = png(64, 64, 1);
        corrupt.truncate(28);
        fs::write(&bad, corrupt).unwrap();
        assert!(theme::read_frame(&bad).is_none());
        assert!(matches!(
            call(root, "GET", &["frame", "GBA"], "", vec![]),
            Reply::Empty(404)
        ));
        assert!(matches!(
            call(root, "POST", &["palette", "forest"], "", vec![]),
            Reply::Empty(204)
        ));
        assert_eq!(
            slot_store::read_slot_state(root).menu_colors,
            MenuColors::Forest
        );
        assert!(fs::read_to_string(&path)
            .unwrap()
            .contains("unrelated=keep me"));
        assert_eq!(
            fs::read_to_string(theme::directory(root).join("slot.state.before")).unwrap(),
            before
        );
        assert!(matches!(
            call(root, "POST", &["palette", "original"], "", vec![]),
            Reply::Empty(204)
        ));
        assert_eq!(
            slot_store::read_slot_state(root).menu_colors,
            MenuColors::Original
        );
    }

    #[test]
    fn child_mode_cannot_open_or_change_themes() {
        let card = card();
        let root = card.path();
        slot_store::write_slot_state(
            root,
            &slot_store::SlotState {
                kid_mode: KidMode::OneShelf,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(matches!(
            call(root, "GET", &[], "", vec![]),
            Reply::Json(403, _)
        ));
        assert!(matches!(
            call(root, "POST", &["palette", "ocean"], "", vec![]),
            Reply::Json(403, _)
        ));
        assert!(matches!(
            call(root, "POST", &["frame", "GBA"], "image/png", png(64, 64, 1)),
            Reply::Json(403, _)
        ));
        assert!(!theme::directory(root).exists());
    }
}
