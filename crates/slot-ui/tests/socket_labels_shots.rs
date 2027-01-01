//! Mockup generator for the core picker's socket labels: redraws the open picker's layers (shell,
//! board, sockets, seated chip, front) on the H700's 640x480 canvas, as `App::draw_core_picker`
//! places them, and dumps the draw list and the faces it samples under
//! `$SCRATCH_PNG_DIR/<console>/` for `tools/socket_labels/raster.py` (bilinear, as the GPU).
//! Does nothing without SCRATCH_PNG_DIR.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slot_store::{Cart, Core, Platform};
use slot_ui::{
    board_face, board_from_shaped, board_interior, board_opening, cart_box, cart_face,
    cart_interior, chip_face, console_seats, gb_chip_face, gb_socket_face, grown, lid_from_shaped,
    lid_opening, padded, seats, shelf_cart_boxed, shelf_cart_shaped, socket_face, Canvas, CartFace,
    Draw, GbShell, Placed, Seats, TexId, CART_W, TURN_PAD,
};

struct Bank {
    dir: PathBuf,
    next: usize,
}

impl Bank {
    fn put(&mut self, f: &CartFace) -> TexId {
        let id = self.next;
        self.next += 1;
        let file = std::fs::File::create(self.dir.join(format!("tex_{id}.png"))).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), f.w, f.h);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(&f.rgba).unwrap();
        TexId::from_raw(id)
    }
}

fn cart(platform: Platform, rom: &str) -> Cart {
    Cart {
        platform,
        stem: "Kart".into(),
        rom: rom.into(),
        label: None,
        code: String::new(),
        shell: None,
        title: String::new(),
        tags: Vec::new(),
    }
}

fn id(t: TexId) -> String {
    format!("{t:?}")
        .trim_start_matches("TexId(")
        .trim_end_matches(')')
        .to_string()
}

fn dump(out: &[Draw]) -> String {
    let mut s = String::new();
    for d in out {
        let _ = match *d {
            Draw::Rect { x, y, w, h, colour } => writeln!(
                s,
                "rect {x} {y} {w} {h} {} {} {} {}",
                colour[0], colour[1], colour[2], colour[3]
            ),
            Draw::Tex {
                x,
                y,
                w,
                h,
                tex,
                alpha,
            } => writeln!(s, "tex {x} {y} {w} {h} {} {alpha}", id(tex)),
            Draw::Turned {
                x,
                y,
                w,
                h,
                tex,
                alpha,
                turn,
            } => writeln!(s, "turned {x} {y} {w} {h} {} {alpha} {turn}", id(tex)),
            _ => Ok(()),
        };
    }
    s
}

/// One console's open picker, the chip seated in socket `seated`.
fn shoot(root: &Path, name: &str, platform: Platform, rom: &str, seated: usize) {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let mut b = Bank { dir, next: 0 };
    let canvas = Canvas::of((640, 480));
    let c = cart(platform, rom);
    let gb = matches!(platform, Platform::Gb | Platform::Gbc);
    let shell = gb.then_some(GbShell::Notched);
    #[cfg(feature = "nds")]
    let card = platform == Platform::Nds;
    #[cfg(not(feature = "nds"))]
    let card = false;
    let boxed = platform.is_console() || card;
    let (board, (lid, turn), interior, s): (Placed, (Placed, f32), CartFace, Seats) = match boxed {
        true => {
            let bx = cart_box(platform);
            let shelf = shelf_cart_boxed(canvas, platform, 100.0, 1.0);
            let board = board_opening(canvas, platform, shelf, 1.0);
            let lid = match card {
                true => slot_ui::lid_from_boxed(canvas, bx, shelf, 1.0),
                false => lid_opening(canvas, platform, shelf, 1.0),
            };
            let s = match card {
                true => slot_ui::CARD_SEATS,
                false => console_seats(platform).unwrap_or(seats(None)),
            };
            (board, lid, board_interior(&c), s)
        }
        false => {
            let shelf = shelf_cart_shaped(canvas, shell, 100.0, 1.0);
            (
                board_from_shaped(canvas, shell, shelf, 1.0),
                lid_from_shaped(canvas, shell, shelf, 1.0),
                cart_interior(&c),
                seats(shell),
            )
        }
    };
    let at = |p: Placed, tex| Draw::Tex {
        x: p.x,
        y: p.y,
        w: p.w,
        h: p.h,
        tex,
        alpha: 1.0,
    };
    let mut out = vec![Draw::Rect {
        x: 0.0,
        y: 0.0,
        w: canvas.w,
        h: canvas.h,
        colour: [0.125, 0.137, 0.161, 1.0],
    }];
    let interior = b.put(&interior);
    let pcb = b.put(&board_face(&c));
    out.push(at(board, interior));
    out.push(at(board, pcb));
    let pair = Core::pair(platform);
    let single = pair[0] == pair[1];
    let mid = |u: [f32; 2]| (u[0] + u[1]) / 2.0;
    let zoom = s.zoom(board);
    for (place, core) in pair.into_iter().enumerate() {
        if single && place == 0 {
            continue;
        }
        let face = match gb {
            true => gb_socket_face(core),
            false => socket_face(core),
        };
        let tex = b.put(&face);
        let su = match single {
            true => mid(s.socket_u),
            false => s.socket_u[place],
        };
        let (x, y) = s.at(board, su, s.socket_v);
        out.push(Draw::Tex {
            x: x.round(),
            y: y.round(),
            w: s.socket_size.0 * zoom,
            h: s.socket_size.1 * zoom,
            tex,
            alpha: 1.0,
        });
    }
    let u = match single {
        true => mid(s.chip_u),
        false => s.chip_u[seated],
    };
    let chip = match gb {
        true => gb_chip_face(Some(pair[seated])),
        false => chip_face(Some(pair[seated])),
    };
    let chip = b.put(&chip);
    let (x, y) = s.at(board, u, s.chip_v);
    let body = Placed {
        x,
        y,
        w: s.chip_size.0 * zoom,
        h: s.chip_size.1 * zoom,
    };
    let g = grown(body, TURN_PAD as f32 * zoom * s.scale);
    out.push(Draw::Turned {
        x: g.x.round(),
        y: g.y.round(),
        w: g.w,
        h: g.h,
        tex: chip,
        alpha: 1.0,
        turn: 0.0,
    });
    let lid_face = b.put(&padded(&cart_face(&c), TURN_PAD));
    let g = grown(lid, TURN_PAD as f32 * lid.w / CART_W as f32);
    out.push(Draw::Turned {
        x: g.x,
        y: g.y,
        w: g.w,
        h: g.h,
        tex: lid_face,
        alpha: 1.0,
        turn,
    });
    let meta = format!(
        "# board {} {} {} {} zoom {zoom} canvas {} {}\n",
        board.x, board.y, board.w, board.h, canvas.w, canvas.h
    );
    std::fs::write(b.dir.join("draws.txt"), meta + &dump(&out)).unwrap();
}

#[test]
fn socket_label_shots() {
    let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") else {
        return;
    };
    let root = PathBuf::from(dir);
    shoot(&root, "gb", Platform::Gb, "Games/GB/Tetris.gb", 1);
    shoot(&root, "gba", Platform::Gba, "Games/GBA/Emerald.gba", 0);
    shoot(&root, "nes", Platform::Nes, "Games/NES/Zelda.nes", 0);
    shoot(&root, "snes", Platform::Snes, "Games/SNES/Mario.sfc", 0);
    shoot(&root, "md", Platform::Md, "Games/MD/Sonic.md", 0);
    shoot(
        &root,
        "neogeo",
        Platform::NeoGeo,
        "Games/NEOGEO/mslug.zip",
        0,
    );
    shoot(&root, "ps1", Platform::Ps1, "Games/PS1/Crash.cue", 0);
    #[cfg(feature = "nds")]
    shoot(&root, "nds", Platform::Nds, "Games/NDS/Kart.nds", 0);
}
