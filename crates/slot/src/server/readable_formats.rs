use std::path::Path;

use serde_json::{json, Value};
use slot_store::{bios_inventory, Platform};

use super::{Reply, Request};

pub(super) fn serve(root: &Path, req: &Request) -> Reply {
    if req.path.len() != 2 {
        return Reply::error(404, "not found");
    }
    if req.method != "GET" {
        return Reply::error(405, "method not allowed");
    }
    Reply::json(formats(root)).with_header("Cache-Control", "no-store")
}

fn formats(root: &Path) -> Value {
    let platforms: Vec<_> = Platform::ALL
        .into_iter()
        .map(|platform| {
            let bios: Vec<_> = bios_inventory(root, platform)
                .into_iter()
                .map(|item| {
                    json!({
                        "condition": item.condition,
                        "anyOf": item.any_of,
                        "folder": item.folder,
                        "present": item.present,
                    })
                })
                .collect();
            json!({
                "tag": platform.dir_name(),
                "name": platform.name(),
                "extensions": platform.extensions(),
                "cartridgeZip": platform.takes_zip(),
                "bios": bios,
            })
        })
        .collect();
    json!({ "platforms": platforms })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_follow_the_scanner_and_build() {
        let card = tempfile::tempdir().unwrap();
        let data = formats(card.path());
        let platforms = data["platforms"].as_array().unwrap();
        for (row, platform) in platforms.iter().zip(Platform::ALL) {
            assert_eq!(row["extensions"], json!(platform.extensions()));
            assert_eq!(
                row["cartridgeZip"],
                platform.accepts(Path::new("game.zip")) && !platform.extensions().contains(&"zip")
            );
        }
        assert_eq!(
            platforms.iter().any(|row| row["tag"] == "NDS"),
            cfg!(feature = "nds")
        );
    }

    #[test]
    fn fds_bios_changes_from_missing_to_present() {
        let card = tempfile::tempdir().unwrap();
        let missing = bios_inventory(card.path(), Platform::Nes);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].any_of, &["disksys.rom"]);
        assert!(missing[0].present.is_empty());
        std::fs::create_dir(card.path().join(slot_store::BIOS_DIR)).unwrap();
        std::fs::write(card.path().join("BIOS/disksys.rom"), b"fixture").unwrap();
        let present = bios_inventory(card.path(), Platform::Nes);
        assert_eq!(present[0].present, ["BIOS/disksys.rom"]);
    }
}
