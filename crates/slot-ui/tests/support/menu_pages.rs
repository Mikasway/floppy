//! Every page of the quick menu, drawn with its real faces and measured on what is drawn.

use std::collections::BTreeSet;

use slot_ui::{
    check_face, heading_face, quick_label_cuts, quick_label_face, quick_name_face, quick_placeholder_face,
    quick_pointer_face, quick_value_face, Canvas, Draw, QuickMenu, QuickMenuFaces,
    QuickRow, QuickValue, TexId, UndoFace, MENU_PAD, QUICK_EDGE, QUICK_LABEL_X,
};

/// A text dim, then lit.
pub type FacePair = [(TexId, u32, u32); 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Label,
    Value,
    Pointer,
    Heading,
}

/// The real faces handed to a menu, to measure what it draws with them.
#[derive(Default)]
pub struct Faces(Vec<Measured>);

struct Measured {
    kind: Kind,
    name: String,
    w: f32,
    h: f32,
    rows: (u32, u32),
    colours: BTreeSet<[u8; 3]>,
}

impl Faces {
    pub fn up(&mut self, kind: Kind, name: &str, face: UndoFace) -> (TexId, u32, u32) {
        let (w, h) = (face.w, face.h);
        self.0.push(Measured {
            kind,
            name: name.to_string(),
            w: w as f32,
            h: h as f32,
            rows: ink_rows(&face),
            colours: colours(&face),
        });
        (TexId::from_raw(self.0.len() - 1), w, h)
    }

    pub fn pair(&mut self, kind: Kind, name: &str, f: impl Fn(bool) -> UndoFace) -> FacePair {
        [false, true].map(|lit| self.up(kind, name, f(lit)))
    }
}

/// One text or pointer on the screen.
#[derive(Clone, Debug)]
pub struct Piece {
    pub kind: Kind,
    pub name: String,
    /// Where its pen starts and ends: its face's padding left out.
    pub from: f32,
    pub to: f32,
    pub top: f32,
    pub bottom: f32,
    pub colours: BTreeSet<[u8; 3]>,
    /// Its first letter to its last.
    pub whole: bool,
}

/// The rows an opaque face shows ink on, first and past the last.
pub fn ink_rows(f: &UndoFace) -> (u32, u32) {
    let inked = |y: &u32| (0..f.w).any(|x| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 128);
    let rows: Vec<u32> = (0..f.h).filter(inked).collect();
    (rows[0], rows[rows.len() - 1] + 1)
}

/// The colours of a face, its black shadow and its soft edges left out.
fn colours(f: &UndoFace) -> BTreeSet<[u8; 3]> {
    f.rgba
        .chunks(4)
        .filter(|p| p[3] == 255)
        .map(|p| [p[0], p[1], p[2]])
        .filter(|c| *c != [0, 0, 0])
        .collect()
}

/// The finished check's gold: every colour of the check but its dark rim.
pub fn check_gold() -> BTreeSet<[u8; 3]> {
    let check = check_face(1);
    let all = colours(&UndoFace { rgba: check.rgba, w: check.w, h: check.h });
    all.into_iter().filter(|c| c[0] > 0x80).collect()
}

pub fn pieces(faces: &Faces, out: &[Draw]) -> Vec<Piece> {
    let find = |tex: TexId| (0..faces.0.len()).find(|i| TexId::from_raw(*i) == tex);
    out.iter()
        .filter_map(|d| {
            let (tex, x, y, w, h, uv) = match *d {
                Draw::Tex { tex, x, y, w, h, .. } => (tex, x, y, w, h, [0.0, 0.0, 1.0, 1.0]),
                Draw::Part { tex, x, y, w, h, uv, .. } => (tex, x, y, w, h, uv),
                _ => return None,
            };
            let face = &faces.0[find(tex)?];
            let pad = match face.kind {
                Kind::Pointer => 0.0,
                _ => MENU_PAD as f32,
            };
            // Pixels of the screen for one of the face, and the columns of the face on show.
            let (sx, sy) = (w / (uv[2] * face.w), h / (uv[3] * face.h));
            let (first, last) = (uv[0] * face.w, (uv[0] + uv[2]) * face.w);
            Some(Piece {
                kind: face.kind,
                name: face.name.clone(),
                from: x + (first.max(pad) - first) * sx,
                to: x + (last.min(face.w - pad) - first) * sx,
                top: y + face.rows.0 as f32 * sy,
                bottom: y + face.rows.1 as f32 * sy,
                colours: face.colours.clone(),
                whole: first <= pad && last >= face.w - pad,
            })
        })
        .collect()
}

/// The pages, each once.
pub fn pages() -> Vec<&'static [QuickRow]> {
    let mut all: Vec<&'static [QuickRow]> = Vec::new();
    for row in QuickRow::ALL {
        if !all.contains(&row.page()) {
            all.push(row.page());
        }
    }
    all
}

/// What each page hides in turn: nothing, then what it hides once linked, paired or signed in
/// and before.
pub fn hidden(page: &[QuickRow]) -> Vec<Vec<QuickRow>> {
    let but = |kept: &[QuickRow]| page.iter().filter(|r| !kept.contains(r)).copied().collect();
    let mut all = vec![Vec::new()];
    if page == QuickRow::SYNC {
        all.extend([but(&QuickRow::SYNC_LINKED), QuickRow::SYNC_LINKED.to_vec()]);
    } else if page == QuickRow::ROMM {
        all.extend([but(&QuickRow::ROMM_SETUP), but(&QuickRow::ROMM_PAIRED)]);
    } else if page == QuickRow::RA {
        all.extend([but(&QuickRow::RA_SIGNED_IN), but(&[QuickRow::RaSignIn])]);
    } else if page == QuickRow::MAIN || page == QuickRow::NETWORK {
        all.push(page[1..3].to_vec());
    }
    all
}

/// What the rows of a page say on their right, one round after another.
pub const ROUNDS: usize = 5;

/// The words of the rows whose value is not a fixed choice, the longest first.
fn said(row: QuickRow) -> &'static [&'static str] {
    use QuickRow as Q;
    match row {
        Q::DateTime => &["AUG 12 2026 8:53 PM", "SEP 30 20:53"],
        Q::Wallpaper | Q::BootScreen => &["Une capture au nom bien trop long pour tenir ici.png", "Floppy"],
        Q::Wifi | Q::Networks => &["WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", "Livebox-de-la-maison-du-fond-5G", "Not Connected", "Off"],
        Q::Romm => &["OFFLINE", "SETUP", "ONLINE"],
        Q::RommServer | Q::RommPairedServer => &["romm.exemple-tres-lo...", "Not Set"],
        Q::RommPort => &["65535"],
        Q::RommStatus => &["Pair again to send saves", "Game saves go to the server", "Paired"],
        Q::SyncLink => &["1234 5678"],
        Q::SyncPeers => &["Salon, Chambre des enfan", "12 Consoles", "None"],
        Q::SyncNow => &["59 min ago", "Just Now", "Never", "Failed", "Syncing"],
        Q::KidShelf => &["Super Nintendo", "All Games", "Kid Games"],
        Q::Nickname => &["WWWWWWWWWWWW", "Mika"],
        Q::Palette | Q::GbPalette => &["Dark Brown", "Auto"],
        Q::GbaBezel | Q::GbBezel | Q::GbcBezel | Q::Bezel => &["AGS-102", "Off"],
        Q::GbaOverlay | Q::GbOverlay | Q::GbcOverlay | Q::Overlay => &["Perfect DMG-EX", "Off"],
        r if r.binds() => &["MENU+SELECT", "SEL+R1", "NONE", "L2"],
        _ => &[],
    }
}

/// The menus' faces in the style and the language of the moment.
pub struct Book {
    pub faces: Faces,
    menu: QuickMenuFaces,
    /// By [`QuickRow::index`].
    said: Vec<Vec<FacePair>>,
    account: [FacePair; 2],
}

impl Book {
    pub fn new() -> Book {
        let mut faces = Faces::default();
        let legend = [(TexId::from_raw(90_000), 1); 8];
        let menu = QuickMenuFaces {
            labels: QuickRow::ALL
                .iter()
                .map(|r| faces.pair(Kind::Label, r.label(), |lit| quick_label_face(*r, lit)))
                .collect(),
            label_cuts: QuickRow::ALL.iter().map(|r| quick_label_cuts(*r)).collect(),
            pointer: faces.up(Kind::Pointer, "pointer", quick_pointer_face()),
            values: QuickValue::ALL
                .iter()
                .map(|v| faces.pair(Kind::Value, v.text(), |lit| quick_value_face(v.text(), lit)))
                .collect(),
            legend,
            legend_light: legend,
            descriptions: [(TexId::from_raw(90_001), 300, 44); 2],
            language_heading: faces.up(Kind::Heading, "Language", heading_face("Language")),
            name_pointer: (TexId::from_raw(90_002), 1, 1),
        };
        let mut words = Vec::new();
        for row in QuickRow::ALL {
            let pairs = said(row)
                .iter()
                .map(|s| faces.pair(Kind::Value, s, |lit| quick_value_face(s, lit)))
                .collect();
            words.push(pairs);
        }
        let account = [
            faces.pair(Kind::Value, "Not Signed In", |l| quick_placeholder_face("Not Signed In", l)),
            faces.pair(Kind::Value, "account", |l| quick_name_face("un_compte_assez_long", l)),
        ];
        Book { faces, menu, said: words, account }
    }

    /// The page of `row` as it is drawn with `row` chosen. The last round leaves the rows of
    /// fixed choices without a value: a page of plain names is centred.
    pub fn draw(&self, canvas: Canvas, row: QuickRow, hidden: &[QuickRow], round: usize) -> Vec<Piece> {
        let word = |r: QuickRow| {
            let pairs = &self.said[r.index()];
            pairs.get(round % pairs.len().max(1)).copied()
        };
        let bound: Vec<Option<FacePair>> =
            QuickRow::ALL.iter().map(|r| word(*r).filter(|_| r.binds())).collect();
        let bare = round + 1 == ROUNDS;
        let turn = |r: QuickRow| QuickValue::ALL[(r.index() + round * 7) % QuickValue::ALL.len()];
        let mut out = Vec::new();
        QuickMenu {
            row,
            hidden,
            off: &[],
            values: QuickRow::ALL.map(|r| Some(turn(r)).filter(|_| !bare && r.child().is_none())),
            clock: word(QuickRow::DateTime),
            wallpaper: word(QuickRow::Wallpaper),
            networks: word(QuickRow::Wifi),
            romm: [QuickRow::Romm, QuickRow::RommServer, QuickRow::RommPort, QuickRow::RommStatus]
                .map(word),
            sync: [QuickRow::SyncLink, QuickRow::SyncPeers, QuickRow::SyncNow]
                .map(|r| word(r).filter(|_| !bare)),
            kid_shelf: word(QuickRow::KidShelf),
            nickname: word(QuickRow::Nickname),
            ra: Some(self.account[round % 2]),
            boot_screen: word(QuickRow::BootScreen),
            faces: Some(&self.menu),
            ground: None,
            palette: word(QuickRow::Palette),
            gba_bezel: word(QuickRow::Bezel),
            gb_bezel: word(QuickRow::Bezel),
            gbc_bezel: word(QuickRow::Bezel),
            bezel: word(QuickRow::Bezel),
            gba_overlay: word(QuickRow::Overlay),
            gb_overlay: word(QuickRow::Overlay),
            gbc_overlay: word(QuickRow::Overlay),
            overlay: word(QuickRow::Overlay),
            bound: Some(&bound),
            description: None,
            over_game: row.page() == QuickRow::PLAY_SCREEN,
            footer_top: 480.0,
            canvas,
        }
        .draw(&mut out);
        pieces(&self.faces, &out)
    }
}

/// What a page of rows gets wrong: its columns, its overlaps, the ink of the chosen row and
/// its pointer. `cap` is how tall the row's letters stand, in the pixel style.
pub fn faults(drawn: &[Piece], w: f32, pixel: bool, cap: f32) -> Vec<String> {
    let mut wrong = Vec::new();
    let of = |kind: Kind| drawn.iter().filter(move |p| p.kind == kind).collect::<Vec<_>>();
    // A name cut short is drawn in two parts: a row is counted by its first.
    let mut labels: Vec<&Piece> = Vec::new();
    for label in of(Kind::Label) {
        if !labels.iter().any(|l| l.name == label.name) {
            labels.push(label);
        }
    }
    let values = of(Kind::Value);
    if labels.is_empty() {
        wrong.push("no row is drawn".into());
        return wrong;
    }
    // The first page shows whole.
    let first = labels.iter().all(|l| QuickRow::MAIN.iter().any(|r| r.label() == l.name));
    if labels.len() > if first { QuickRow::MAIN.len() } else { 6 } {
        wrong.push(format!("{} rows", labels.len()));
    }
    for (what, ends) in [
        ("labels start at", labels.iter().map(|l| l.from.round()).collect::<Vec<_>>()),
        ("values end at", values.iter().map(|v| v.to.round()).collect()),
    ] {
        let (lo, hi) = ends.iter().fold((f32::MAX, f32::MIN), |(a, b), e| (a.min(*e), b.max(*e)));
        // A name scaled to its room is set to the nearest pixel.
        if hi - lo > 1.0 {
            wrong.push(format!("{what} {ends:?}"));
        }
    }
    for l in of(Kind::Label) {
        if l.from < QUICK_LABEL_X - 1.0 || l.to > w - QUICK_EDGE + 1.0 {
            wrong.push(format!("{:?} from {} to {}", l.name, l.from, l.to));
        }
        for v in &values {
            if l.top < v.bottom && v.top < l.bottom && v.from < l.to {
                wrong.push(format!("{:?} under {:?} by {} px", l.name, v.name, l.to - v.from));
            }
        }
    }
    // Every value of these pages has a size that fits beside its name.
    for v in values.iter().filter(|v| !v.whole) {
        wrong.push(format!("{:?} is cut", v.name));
    }
    // Gold tells the chosen row alone.
    for h in of(Kind::Heading) {
        if !h.colours.is_disjoint(&check_gold()) {
            wrong.push(format!("the heading {:?} is gold", h.name));
        }
    }
    let pointers = of(Kind::Pointer);
    let &[pointer] = pointers.as_slice() else {
        wrong.push(format!("{} pointers", pointers.len()));
        return wrong;
    };
    let want = match pixel {
        true => check_gold(),
        false => BTreeSet::from([[0xf6, 0xf4, 0xef]]),
    };
    for p in drawn.iter().filter(|p| p.top < pointer.bottom && pointer.top < p.bottom) {
        // The normal style keeps a value still to be set grey.
        if !p.colours.is_subset(&want) && (pixel || p.name != "Not Signed In") {
            wrong.push(format!("the chosen {:?} is drawn in {:x?}", p.name, p.colours));
        }
    }
    let tall = pointer.bottom - pointer.top;
    if pixel && tall != cap {
        wrong.push(format!("the pointer stands {tall} px beside letters of {cap}"));
    }
    wrong
}
