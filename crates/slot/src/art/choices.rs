//! The sources a game's label can be taken from, asked one at a time when the player picks one.

use std::path::Path;

use slot_store::{Cart, Platform};

use super::index::ArtIndex;
use super::make::Kind;
use super::source::Source;
use super::{blocked, cart_photos, covers, floppy_set, jobs, source, whole};
use crate::update::UpdateFail;

/// The sources that may know the games of a cart's console.
pub fn sources(cart: &Cart) -> Vec<Source> {
    if cart.platform == Platform::Port || blocked::is_blocked(cart.platform, &cart.stem) {
        return Vec::new();
    }
    [
        (Source::Floppy, floppy_set::system(cart.platform).is_some()),
        (Source::Slot, !cart.platform.is_console()),
        (Source::LaunchBox, !cart_photos::specs(cart).is_empty()),
        // A disc console's box is the front of its case, not a picture of its disc.
        (Source::Libretro, covers::system(cart.platform).is_some() && !slot_ui::disc_case(cart.platform)),
    ]
    .into_iter()
    .filter_map(|(source, knows)| knows.then_some(source))
    .collect()
}

/// The game's label from one source, noted as its own. None when that source has none.
pub fn find(
    root: &Path,
    cart: &Cart,
    from: Source,
    index: &dyn Fn() -> Result<ArtIndex, UpdateFail>,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    if !sources(cart).contains(&from) {
        return Ok(None);
    }
    let failed = std::cell::RefCell::new(None);
    let noticed = |url: &str| {
        fetch(url).inspect_err(|e| {
            if *e != UpdateFail::Download {
                *failed.borrow_mut() = Some(e.clone());
            }
        })
    };
    let label = ask(root, cart, from, index, &noticed)?;
    match (label, failed.into_inner()) {
        // A server that refused may have it.
        (None, Some(e)) => Err(e),
        (label, _) => Ok(label),
    }
}

fn ask(
    root: &Path,
    cart: &Cart,
    from: Source,
    index: &dyn Fn() -> Result<ArtIndex, UpdateFail>,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>,
) -> Result<Option<Vec<u8>>, UpdateFail> {
    if from == Source::Floppy {
        floppy_set::ask_again(cart.platform);
    }
    // A server that refuses one file does not keep the next address from being tried.
    let next = |url: &str| {
        fetch(url).map_err(|e| match e {
            UpdateFail::Bad => UpdateFail::Download,
            e => e,
        })
    };
    match from {
        Source::Floppy => match floppy_set::label(root, cart, &mut |url| fetch(url))? {
            // Not asked is not the same as not there.
            None if !floppy_set::reached(cart.platform) => Err(UpdateFail::Offline),
            label => Ok(label),
        },
        Source::Slot => jobs::slot_label(root, cart, Kind::Real, &index()?, &mut |url| fetch(url)),
        Source::LaunchBox => {
            for spec in cart_photos::specs(cart) {
                let photos = cart_photos::PhotoIndex::load(root, spec);
                if let Some(png) = cart_photos::cut_label(root, cart, spec, &photos, &next)? {
                    return Ok(Some(png));
                }
            }
            Ok(None)
        }
        Source::Libretro => {
            let names = covers::names(root, cart.platform, fetch)?;
            let Some(cover) = covers::cover(root, cart, &names, &next)? else {
                return Ok(None);
            };
            // A box is of another shape than the label: all of it is shown.
            let label = whole::whole_label(&cover, cart);
            if let Some(png) = &label {
                let region = source::of(root, &cover).and_then(|o| o.region);
                source::note(root, png, Source::Libretro, region.as_deref());
            }
            Ok(label)
        }
        Source::Player | Source::Title => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::source::{self, NOTES};
    use crate::cart_workers_tests::png_of;

    fn game(root: &Path, platform: Platform, name: &str) -> Cart {
        let rom = root.join("Games").join(platform.dir_name()).join(name);
        std::fs::create_dir_all(rom.parent().unwrap()).unwrap();
        std::fs::write(&rom, b"rom").unwrap();
        slot_store::scan_platform(root, platform).unwrap().remove(0)
    }

    fn no_index() -> Result<ArtIndex, UpdateFail> {
        panic!("the Slot set was asked")
    }

    /// Each source answers for itself, from the server it always had, and says its region.
    #[test]
    fn a_source_is_asked_alone_and_noted_with_its_region() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let cart = game(d.path(), Platform::Psp, "Alpha (France).iso");
        let set = br#"{"Alpha (France)":{"region":"fr","support-texture":"files/ab/a.png"}}"#;
        let fetch = |url: &str| match url.strip_prefix(floppy_set::FLOPPY_ART) {
            Some("PSP.json") => Ok(set.to_vec()),
            Some("files/ab/a.png") => Ok(png_of((64, 40))),
            _ => panic!("{url} was asked"),
        };
        let png = find(d.path(), &cart, Source::Floppy, &no_index, &fetch).unwrap().unwrap();
        let origin = source::of(d.path(), &png).unwrap();
        assert_eq!((origin.source, origin.region.as_deref()), (Source::Floppy, Some("fr")));
        // Nothing of a server's address, nor of an account, is written down.
        let notes = std::fs::read_to_string(d.path().join(NOTES)).unwrap();
        assert!(!notes.contains("http"), "{notes}");
    }

    /// Gamebit's choices are for the disc: a box is not one.
    #[test]
    fn a_box_is_not_offered_for_a_disc() {
        let d = tempfile::tempdir().unwrap();
        for (platform, name) in [(Platform::Ps1, "Alpha (Europe).iso"), (Platform::Dc, "Alpha (Europe).cdi")] {
            let rom = d.path().join("Games").join(platform.dir_name()).join(name);
            let cart = Cart { platform, rom, ..crate::cart_workers_tests::cart(d.path(), platform, 0, None) };
            let from = sources(&cart);
            assert!(!from.contains(&Source::Libretro) && from.contains(&Source::LaunchBox), "{platform:?}: {from:?}");
        }
    }

    #[test]
    fn a_box_is_laid_whole_on_the_label() {
        let d = tempfile::tempdir().unwrap();
        let cart = game(d.path(), Platform::Snes, "Alpha (Europe).sfc");
        let fetch = |url: &str| match url {
            _ if url.ends_with(".index") => Ok(b"Alpha (Europe).png\nBeta (USA).png\n".to_vec()),
            _ if url.ends_with("Alpha%20%28Europe%29.png") => Ok(png_of((40, 90))),
            _ => panic!("{url} was asked"),
        };
        let png = find(d.path(), &cart, Source::Libretro, &no_index, &fetch).unwrap().unwrap();
        let (_, w, h) = slot_ui::decode_png_bytes(&png).unwrap();
        let (lw, lh) = slot_ui::label_size(&cart);
        assert_eq!(w * lh, h * lw, "the shelf would cut it");
        let origin = source::of(d.path(), &png).unwrap();
        assert_eq!((origin.source, origin.region.as_deref()), (Source::Libretro, Some("eu")));
    }

    #[test]
    fn a_refused_box_is_taken_from_the_mirror() {
        let d = tempfile::tempdir().unwrap();
        let cart = game(d.path(), Platform::Snes, "Alpha (Europe).sfc");
        let ask = |mirror: Result<Vec<u8>, UpdateFail>| {
            let fetch = |url: &str| match url {
                _ if url.ends_with(".index") => Ok(b"Alpha (Europe).png\n".to_vec()),
                _ if url.contains("thumbnails.libretro.com") => Err(UpdateFail::Bad),
                _ => mirror.clone(),
            };
            find(d.path(), &cart, Source::Libretro, &no_index, &fetch)
        };
        assert_eq!(ask(Err(UpdateFail::Download)), Err(UpdateFail::Bad));
        assert!(ask(Ok(png_of((40, 90)))).unwrap().is_some());
    }

    #[test]
    fn a_set_that_cannot_be_reached_is_not_a_game_without_a_picture() {
        let _alone = floppy_set::alone_with_the_set();
        let d = tempfile::tempdir().unwrap();
        let cart = game(d.path(), Platform::Psp, "Alpha.iso");
        let ask = |fetch: &dyn Fn(&str) -> Result<Vec<u8>, UpdateFail>| {
            find(d.path(), &cart, Source::Floppy, &no_index, fetch)
        };
        assert!(ask(&|_| Err(UpdateFail::Offline)).is_err());
        // Asked again at once, the picture refused by a busy server, then truly not there.
        let set = br#"{"Alpha":{"support-texture":"files/ab/a.png"}}"#;
        let with = |e: UpdateFail| {
            move |url: &str| match url.ends_with("PSP.json") {
                true => Ok(set.to_vec()),
                false => Err(e.clone()),
            }
        };
        assert_eq!(ask(&with(UpdateFail::Bad)), Err(UpdateFail::Bad));
        assert_eq!(ask(&with(UpdateFail::Download)), Ok(None));
    }
}
