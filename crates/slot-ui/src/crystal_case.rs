use slot_gfx::Draw;

const HINGE: f32 = 0.062;
const RIM: f32 = 0.018;

pub(crate) fn draw(room: [f32; 4], (tex, w, h): crate::NetFace, out: &mut Vec<Draw>) {
    let (case, cover) = layout(room, w as f32, h as f32);
    let [x, y, w, h] = case;
    let hinge = HINGE * w;
    let rim = RIM * h;
    let mut rect = |[x, y, w, h]: [f32; 4], colour| out.push(Draw::Rect { x, y, w, h, colour });

    rect([x + rim, y + rim, w, h], [0.0, 0.0, 0.0, 0.32]);
    rect(case, [0.71, 0.83, 0.90, 0.68]);
    rect(
        [x + rim, y + rim, w - 2.0 * rim, h - 2.0 * rim],
        [0.12, 0.22, 0.29, 0.78],
    );
    rect(
        [x + rim, y + rim, hinge - rim, h - 2.0 * rim],
        [0.72, 0.87, 0.94, 0.23],
    );
    rect(
        [x + hinge, y + rim, 1.0, h - 2.0 * rim],
        [0.91, 0.97, 1.0, 0.7],
    );
    for fraction in [0.21, 0.79] {
        let tab = y + h * fraction;
        rect(
            [x + rim * 1.5, tab, hinge - 2.0 * rim, rim * 2.6],
            [0.05, 0.10, 0.16, 0.64],
        );
        rect(
            [x + rim * 1.5, tab, hinge - 2.0 * rim, 1.0],
            [1.0, 1.0, 1.0, 0.58],
        );
    }
    rect(
        [x + hinge + rim, y + rim * 0.5, w - hinge - rim * 2.0, 1.0],
        [1.0, 1.0, 1.0, 0.86],
    );
    let [x, y, w, h] = cover;
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: 1.0,
    });
}

fn layout(
    [left, top, room_w, room_h]: [f32; 4],
    cover_w: f32,
    cover_h: f32,
) -> ([f32; 4], [f32; 4]) {
    let h = (room_h * 0.96).min(room_w * 0.96 / 1.13);
    let w = h * 1.13;
    let x = left + (room_w - w) / 2.0;
    let y = top + (room_h - h) / 2.0;
    let rim = h * RIM;
    let well_left = x + w * HINGE + rim;
    let well_w = x + w - rim - well_left;
    let well_h = h - 2.0 * rim;
    let scale = (well_w / cover_w).min(well_h / cover_h);
    let cw = cover_w * scale;
    let ch = cover_h * scale;
    (
        [x, y, w, h],
        [well_left + (well_w - cw) / 2.0, y + (h - ch) / 2.0, cw, ch],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_and_full_cover_stay_centred_at_both_widths() {
        for width in [640.0, 720.0] {
            for (artw, arth) in [(640.0, 640.0), (600.0, 130.0), (85.0, 900.0)] {
                let ([x, y, w, h], [cx, cy, cw, ch]) =
                    layout([16.0, 40.0, width - 32.0, 350.0], artw, arth);
                assert!((x + w / 2.0 - width / 2.0).abs() < 0.01);
                assert!((cy + ch / 2.0 - (y + h / 2.0)).abs() < 0.01);
                assert!((cw / ch - artw / arth).abs() < 0.01);
                assert!((cx + cw / 2.0 - (x + (1.0 + HINGE) * w / 2.0)).abs() < 0.01);
                assert!(cx >= x && cx + cw <= x + w && cy >= y && cy + ch <= y + h);
            }
        }
    }
}
