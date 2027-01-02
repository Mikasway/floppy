use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use slot_store::{form_of, with_form, Cart, Outline, ShellChoice, ShellFinish};
use slot_ui::house_label::{pale_for, Label};
use slot_ui::{
    bare_face, cart_backing, cart_face_with, cart_interior, gb_shell_of, home_mould_of, label_cover,
    label_size, leave_word, reset_word, shell_for, shell_presets, shows_interior, whole_cover_bytes, whole_rgba, CartFace,
    Finish, HomeMould, StudioGlyph,
};

use crate::studio::{LabelKind, Legend};
use crate::studio_view::well_of;

pub const CHIP: u32 = 48;

/// Every legend of the studio's footer: its button and its word.
pub fn legends() -> [(Legend, StudioGlyph, &'static str); 9] {
    [
        (Legend::Back, StudioGlyph::B, "Back"),
        (Legend::Leave, StudioGlyph::B, leave_word()),
        (Legend::Open, StudioGlyph::A, "Open"),
        (Legend::Apply, StudioGlyph::A, "Apply"),
        (Legend::Write, StudioGlyph::A, "Write"),
        (Legend::Change, StudioGlyph::LeftRight, "Change"),
        (Legend::Adjust, StudioGlyph::LeftRight, "-/+"),
        (Legend::Reset, StudioGlyph::X, reset_word()),
        (Legend::Hex, StudioGlyph::Y, "Hex"),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewJob {
    pub session: u64,
    pub gen: u64,
    pub cart: Cart,
    pub ground: Option<[u8; 3]>,
    pub text: bool,
    pub marker: bool,
    pub real: Option<PathBuf>,
    pub logo: Option<PathBuf>,
    pub wheel: Option<PathBuf>,
    pub existing: Option<PathBuf>,
    /// The front tried on a disc console's case.
    pub front: Option<PathBuf>,
    pub look: Option<crate::art::index::Look>,
    /// An applied label is still being written: asked again once it is on disk, for the bare
    /// shell to follow its mould.
    pub writing: bool,
}

pub const HAND_FRAMES: u32 = 64;
pub const HAND_COLS: u32 = 8;

pub struct StudioFaces {
    pub session: u64,
    pub gen: u64,
    pub faces: Vec<(LabelKind, CartFace)>,
    /// Each face's label well, on the mould it was drawn on.
    pub wells: Vec<(LabelKind, [u32; 4])>,
    pub bare: CartFace,
    pub under: Option<[CartFace; 2]>,
    pub hand: Option<Box<slot_ui::HandReveal>>,
}

pub struct ChipAtlas {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

#[derive(Default)]
pub struct Cache {
    session: u64,
    /// By the well's size, and whether the label lies whole in it.
    covers: HashMap<(LabelKind, (u32, u32), bool), Vec<u8>>,
    logo: Option<(Label, [u8; 3])>,
    worn: Option<Worn>,
    fronts: HashMap<PathBuf, Option<Vec<u8>>>,
}

impl Cache {
    fn front(&mut self, path: &std::path::Path) -> Option<Vec<u8>> {
        let read = || {
            let bytes = crate::art::make::read_art(path).ok()?;
            let png = crate::art::make::as_png(&bytes)?;
            crate::cart_build::caught(|| slot_ui::front_art(&png)).flatten()
        };
        self.fronts.entry(path.to_path_buf()).or_insert_with(read).clone()
    }
}

/// The worn label's face as the session first read it. Applying another label rewrites its file
/// (`apply_label`) and writing by hand removes it; the sheet still offers the label the cart came
/// in with, which the kept copy restores.
struct Worn {
    mould: Option<HomeMould>,
    art: Vec<u8>,
    face: CartFace,
    well: [u32; 4],
    /// The picture's own file, for the forms the player tries it on.
    file: Vec<u8>,
}

fn worn_face(
    cart: &Cart,
    path: &std::path::Path,
    cache: &mut Cache,
) -> Option<(CartFace, [u32; 4])> {
    if form_of(cart.shell).is_some() {
        // Read on its automatic cart first: another label may be written over it later.
        if cache.worn.is_none() {
            let auto = Cart { shell: with_form(cart.shell, None), ..cart.clone() };
            worn_face(&auto, path, cache)?;
        }
        let (w, h) = label_size(cart);
        let art = whole_cover_bytes(&cache.worn.as_ref()?.file, w, h)?;
        return Some((cart_face_with(cart, Some(art)), well_of(cart)));
    }
    let mould = home_mould_of(cart);
    let worn = match cache.worn.take() {
        Some(mut worn) => {
            // Redrawn for the shell chosen since, on the mould the label came in with: the file's
            // while it keeps that shape, the kept copy's once another label was written over it.
            let on = match worn.mould == mould {
                true => Some(cart.clone()),
                false => kept_copy(cart, path)
                    .map(|kept| wearing(cart, &kept))
                    .filter(|c| home_mould_of(c) == worn.mould),
            };
            if let Some(on) = on {
                worn.face = cart_face_with(&on, Some(worn.art.clone()));
                worn.well = well_of(&on);
            }
            worn
        }
        None => {
            let size = label_size(cart);
            let art = label_cover(path, size.0, size.1)?;
            Worn {
                mould,
                face: cart_face_with(cart, Some(art.clone())),
                art,
                well: well_of(cart),
                file: slot_ui::plain_file::read(path, slot_ui::MAX_PICTURE_BYTES).unwrap_or_default(),
            }
        }
    };
    let face = CartFace {
        rgba: worn.face.rgba.clone(),
        w: worn.face.w,
        h: worn.face.h,
    };
    let well = worn.well;
    cache.worn = Some(worn);
    Some((face, well))
}

/// The copy `studio_apply` keeps of the worn label before writing another over it.
fn kept_copy(cart: &Cart, label: &std::path::Path) -> Option<PathBuf> {
    let root = label.ancestors().nth(3)?;
    if crate::art::make::label_path(root, cart) != label {
        return None;
    }
    crate::art::make::kept_label(root, cart).ok().flatten()
}

fn logo_art(job: &PreviewJob, size: (u32, u32), cache: &mut Cache) -> Option<Vec<u8>> {
    let tint = job.ground.filter(|_| !job.text);
    if let (None, Some(logo)) = (tint, job.logo.as_deref()) {
        return match form_of(job.cart.shell) {
            Some(_) => slot_ui::label_art_from(&job.cart, logo, size.0, size.1),
            None => label_cover(logo, size.0, size.1),
        };
    }
    if cache.logo.is_none() {
        let wheel = crate::art::make::read_art(job.wheel.as_deref()?).ok()?;
        let wheel = crate::art::make::as_png(&wheel)?;
        let look = job.look.as_ref();
        let auto = crate::art::make::automatic_ground(&wheel, look, &job.cart.stem);
        let band = look.and_then(|l| l.band);
        let label = Label::from_png(&wheel, auto, job.cart.platform, band)?;
        cache.logo = Some((label, auto));
    }
    let (label, auto) = cache.logo.as_mut()?;
    label.set_deep(&tint.unwrap_or(*auto));
    match form_of(job.cart.shell) {
        Some(_) => whole_rgba(label.rgba().to_vec(), label.size(), size),
        None => label.covered(size.0, size.1),
    }
}

pub fn build(job: PreviewJob, cache: &mut Cache) -> StudioFaces {
    if cache.session != job.session {
        *cache = Cache {
            session: job.session,
            ..Cache::default()
        };
    }
    let size = label_size(&job.cart);
    let tinted = job
        .ground
        .filter(|_| job.text)
        .map(|c| slot_ui::text_label(&job.cart, c));
    let mut faces = vec![(LabelKind::Hand, cart_face_with(&job.cart, None))];
    let named = well_of(&job.cart);
    let mut wells = vec![(LabelKind::Hand, named)];
    let worn = tinted.is_none().then_some(&job.existing);
    if let Some(text) = tinted {
        faces.push((LabelKind::Existing, cart_face_with(&job.cart, Some(text))));
        wells.push((LabelKind::Existing, named));
    }
    for (kind, path) in [
        (LabelKind::Existing, worn.unwrap_or(&None)),
        (LabelKind::Real, &job.real),
    ] {
        let Some(path) = path else { continue };
        // On the mould the shelf draws this label with once it is worn (#12): a scan's shape
        // picks it, not the name.
        let labelled = wearing(&job.cart, path);
        if kind == LabelKind::Existing {
            if let Some((face, well)) = worn_face(&labelled, path, cache) {
                faces.push((kind, face));
                wells.push((kind, well));
            }
            continue;
        }
        let (size, whole) = (label_size(&labelled), form_of(job.cart.shell).is_some());
        if let std::collections::hash_map::Entry::Vacant(slot) = cache.covers.entry((kind, size, whole)) {
            // A PSP disc picture is set in the UMD's window as on the shelf (`label_art_from`).
            let art = match job.cart.platform {
                slot_store::Platform::Psp => {
                    slot_ui::label_art_from(&job.cart, path, size.0, size.1)
                }
                _ if form_of(job.cart.shell).is_some() => {
                    slot_ui::label_art_from(&job.cart, path, size.0, size.1)
                }
                _ => label_cover(path, size.0, size.1),
            };
            if let Some(art) = art {
                slot.insert(art);
            }
        }
        if let Some(art) = cache.covers.get(&(kind, size, whole)) {
            faces.push((kind, cart_face_with(&labelled, Some(art.clone()))));
            wells.push((kind, well_of(&labelled)));
        }
    }
    if job.logo.is_some() || job.wheel.is_some() {
        if let Some(art) = logo_art(&job, size, cache) {
            faces.push((LabelKind::Logo, cart_face_with(&job.cart, Some(art))));
            wells.push((LabelKind::Logo, named));
        }
    }
    if slot_ui::disc_case(job.cart.platform) {
        let art = job.front.as_deref().and_then(|path| cache.front(path));
        faces.push((LabelKind::Case, slot_ui::case_face(&job.cart, art)));
    }
    let hand = job
        .marker
        .then(|| slot_ui::hand_reveal(&job.cart, HAND_FRAMES))
        .flatten()
        .map(Box::new);
    if let Some(hand) = &hand {
        slot_ui::hand::marker_art(hand.ink);
    }
    StudioFaces {
        hand,
        session: job.session,
        gen: job.gen,
        // The cart as it is now: the worn label's mould, the name's without one.
        bare: bare_face(
            &job.existing
                .as_deref()
                .map_or(job.cart.clone(), |p| wearing(&job.cart, p)),
        ),
        under: shows_interior(&job.cart).then(|| {
            [
                cart_interior(&job.cart),
                cart_backing(gb_shell_of(&job.cart)),
            ]
        }),
        faces,
        wells,
    }
}

fn wearing(cart: &Cart, label: &std::path::Path) -> Cart {
    Cart {
        label: Some(label.to_path_buf()),
        ..cart.clone()
    }
}

/// The pixel style's steps on a chip: four squares of the lettering's to a side.
pub const CELL: u32 = 4;

/// A disc `size` across as a staircase of `CELL` squares: which of its pixels are inside.
pub fn stair_disc(size: u32) -> Vec<bool> {
    let n = (size / CELL) as i32;
    let inside = |v: u32| (2 * (v / CELL) as i32 + 1 - n).pow(2);
    (0..size * size).map(|i| inside(i % size) + inside(i / size) <= n * n).collect()
}

fn disc(cell: &mut [u8]) {
    let (whole, shape) = (cell.to_vec(), stair_disc(CHIP));
    for (i, on) in shape.into_iter().enumerate() {
        let (x, y) = (i as u32 % CHIP, i as u32 / CHIP);
        // Each square of the stairs in one colour, its middle's.
        let mid = |v: u32| v / CELL * CELL + CELL / 2;
        let from = ((mid(y) * CHIP + mid(x)) * 4) as usize;
        cell[i * 4..i * 4 + 3].copy_from_slice(&whole[from..from + 3]);
        cell[i * 4 + 3] = 255 * on as u8;
    }
}

fn solid(rgb: [u8; 3]) -> Vec<u8> {
    [rgb[0], rgb[1], rgb[2], 255].repeat((CHIP * CHIP) as usize)
}

fn ground_chip(deep: [u8; 3]) -> Vec<u8> {
    let pale = pale_for(deep);
    let mut out = Vec::with_capacity((CHIP * CHIP * 4) as usize);
    for y in 0..CHIP {
        for x in 0..CHIP {
            let t = (x + y) as f32 / (2 * CHIP - 2) as f32;
            for c in 0..3 {
                out.push((deep[c] as f32 + (pale[c] as f32 - deep[c] as f32) * t) as u8);
            }
            out.push(255);
        }
    }
    out
}

fn plastic_chip(cart: &Cart, shell: ShellChoice) -> Vec<u8> {
    let mut tinted = cart.clone();
    tinted.shell = Some(shell);
    let face = bare_face(&tinted);
    let backing = cart_backing(gb_shell_of(&tinted));
    let (x0, y0) = (face.w / 2 - 10, face.h / 2 - 10);
    let mut out = Vec::with_capacity((CHIP * CHIP * 4) as usize);
    for y in 0..CHIP {
        for x in 0..CHIP {
            let (sx, sy) = (x0 + x * 20 / CHIP, y0 + y * 20 / CHIP);
            let i = ((sy * face.w + sx) * 4) as usize;
            let a = face.rgba[i + 3] as u32;
            for c in 0..3 {
                let under = match backing.w == face.w {
                    true => backing.rgba[((sy * backing.w + sx) * 4) as usize + c] as u32,
                    false => 0,
                };
                out.push(((face.rgba[i + c] as u32 * a + under * (255 - a)) / 255) as u8);
            }
            out.push(255);
        }
    }
    out
}

fn rainbow() -> Vec<u8> {
    let mut out = Vec::with_capacity((CHIP * CHIP * 4) as usize);
    for y in 0..CHIP {
        for x in 0..CHIP {
            let mid = CHIP as f32 / 2.0 - 0.5;
            let angle = (y as f32 - mid).atan2(x as f32 - mid).to_degrees() + 180.0;
            let rgb = slot_ui::hue::hsl_to_rgb(angle, 0.75, 0.55);
            out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    out
}

fn shell_of(preset: slot_ui::Shell) -> ShellChoice {
    ShellChoice {
        outline: Outline::Auto,
        colour: preset.colour,
        finish: match preset.finish {
            Finish::Solid => ShellFinish::Solid,
            Finish::Translucent => ShellFinish::Clear,
            Finish::Glitter => ShellFinish::Glitter,
        },
    }
}

pub fn chip_atlas(cart: &Cart, ground: Option<[u8; 3]>) -> ChipAtlas {
    let presets = shell_presets();
    let n = presets.len() as u32 + 3;
    let (w, h) = (n * CHIP, 2 * CHIP);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let dark = [0x2a, 0x2a, 0x2e];
    let current = shell_of(shell_for(cart));
    let mut put = |cell: u32, row: u32, mut chip: Vec<u8>| {
        disc(&mut chip);
        for y in 0..CHIP {
            let from = (y * CHIP * 4) as usize;
            let to = (((row * CHIP + y) * w + cell * CHIP) * 4) as usize;
            rgba[to..to + (CHIP * 4) as usize]
                .copy_from_slice(&chip[from..from + (CHIP * 4) as usize]);
        }
    };
    for (i, (_, preset)) in presets.iter().enumerate() {
        put(i as u32, 0, plastic_chip(cart, shell_of(*preset)));
        put(i as u32, 1, ground_chip(preset.colour));
    }
    let tail = presets.len() as u32;
    put(tail, 0, plastic_chip(cart, current));
    put(tail, 1, ground.map_or_else(|| solid(dark), ground_chip));
    put(tail + 1, 0, solid(dark));
    put(tail + 1, 1, solid(dark));
    put(tail + 2, 0, rainbow());
    put(tail + 2, 1, rainbow());
    ChipAtlas { rgba, w, h }
}

pub enum StudioAsk {
    Preview(PreviewJob),
    Chips(Cart, Option<[u8; 3]>),
}

pub enum StudioDone {
    Preview(StudioFaces),
    Chips(ChipAtlas),
}

pub struct StudioWorker {
    jobs: Sender<StudioAsk>,
    done: Receiver<StudioDone>,
}

impl StudioWorker {
    pub fn spawn() -> StudioWorker {
        let (jobs, rx) = channel::<StudioAsk>();
        let (tx, done) = channel::<StudioDone>();
        std::thread::spawn(move || {
            let mut cache = Cache::default();
            while let Ok(first) = rx.recv() {
                let mut newest = None;
                let mut chips = Vec::new();
                for ask in std::iter::once(first).chain(rx.try_iter()) {
                    match ask {
                        StudioAsk::Preview(job) => newest = Some(job),
                        StudioAsk::Chips(cart, ground) => chips.push((cart, ground)),
                    }
                }
                for (cart, ground) in chips {
                    if tx
                        .send(StudioDone::Chips(chip_atlas(&cart, ground)))
                        .is_err()
                    {
                        return;
                    }
                }
                if let Some(job) = newest {
                    if tx
                        .send(StudioDone::Preview(build(job, &mut cache)))
                        .is_err()
                    {
                        return;
                    }
                }
            }
        });
        StudioWorker { jobs, done }
    }

    pub fn ask(&self, job: PreviewJob) {
        let _ = self.jobs.send(StudioAsk::Preview(job));
    }

    pub fn ask_chips(&self, cart: Cart, ground: Option<[u8; 3]>) {
        let _ = self.jobs.send(StudioAsk::Chips(cart, ground));
    }

    pub fn take(&self) -> Option<StudioDone> {
        self.done.try_recv().ok()
    }
}
