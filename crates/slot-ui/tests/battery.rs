use slot_power::{Battery, Charge};
use slot_store::BatteryDisplay;
use slot_ui::{draw_gauge, Draw, Gauge, Printed, TexId, ART_PX, GAUGE_H, GAUGE_W, HUD_INK, WALL};

/// Narrower or wider than every part of the capsule, so the text is told apart by its width.
fn percent_face() -> Printed {
    Printed { face: None, w: 37 }
}

fn gauge(battery: Option<Battery>) -> Gauge {
    Gauge {
        battery,
        percent: percent_face(),
        display: BatteryDisplay::Both,
    }
}

fn quads(out: &[Draw]) -> Vec<(f32, f32, f32, f32)> {
    out.iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, y, w, h, .. } | Draw::Tex { x, y, w, h, .. } => Some((x, y, w, h)),
            _ => None,
        })
        .collect()
}

fn at(percent: u8, charge: Charge) -> Option<Battery> {
    Some(Battery { percent, charge })
}

#[test]
fn nothing_moves_when_the_charge_state_changes() {
    let mut idle = Vec::new();
    let mut charging = Vec::new();
    draw_gauge(
        24.0,
        400.0,
        gauge(at(68, Charge::Discharging)),
        None,
        HUD_INK,
        &mut idle,
    );
    draw_gauge(
        24.0,
        400.0,
        gauge(at(68, Charge::Charging)),
        Some(TexId::from_raw(7)),
        HUD_INK,
        &mut charging,
    );
    let idle = quads(&idle);
    for q in idle.iter() {
        assert!(
            quads(&charging).contains(q),
            "{q:?} moved or vanished when charging started"
        );
    }
}

#[test]
fn the_bolt_is_only_drawn_while_charging() {
    let bolt = |charge| {
        let mut out = Vec::new();
        draw_gauge(
            24.0,
            400.0,
            gauge(at(68, charge)),
            Some(TexId::from_raw(7)),
            HUD_INK,
            &mut out,
        );
        out.iter()
            .any(|d| matches!(d, Draw::Tex { tex: t, .. } if *t == TexId::from_raw(7)))
    };
    assert!(bolt(Charge::Charging));
    assert!(!bolt(Charge::Discharging));
    assert!(!bolt(Charge::Full));
    assert!(!bolt(Charge::Unknown));
}

fn cells(percent: u8) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    draw_gauge(
        24.0,
        400.0,
        gauge(at(percent, Charge::Discharging)),
        None,
        HUD_INK,
        &mut out,
    );
    // The cells are the only green or red squares: the capsule wears the ink.
    out.iter()
        .filter_map(|d| match *d {
            Draw::Rect { x, y, w, h, colour } if colour != rgba(HUD_INK) && colour[3] == 1.0 => {
                Some((x, y, w, h))
            }
            _ => None,
        })
        .collect()
}

fn rgba(ink: [u8; 3]) -> [f32; 4] {
    [ink[0] as f32 / 255.0, ink[1] as f32 / 255.0, ink[2] as f32 / 255.0, 1.0]
}

#[test]
fn the_cells_follow_the_charge_a_quarter_each_inside_the_capsule() {
    for (percent, lit) in [(0u8, 0u8), (1, 1), (25, 1), (26, 2), (50, 2), (75, 3), (99, 4), (100, 4)] {
        assert_eq!(slot_ui::cells_lit(percent), lit, "{percent}%");
    }
    for percent in [1u8, 50, 100] {
        let mut out = Vec::new();
        draw_gauge(24.0, 400.0, gauge(at(percent, Charge::Discharging)), None, HUD_INK, &mut out);
        let capsule_left = out
            .iter()
            .filter_map(|d| match *d {
                Draw::Rect { x, .. } => Some(x),
                _ => None,
            })
            .fold(f32::MAX, f32::min);
        let drawn = cells(percent);
        assert_eq!(drawn.len(), usize::from(slot_ui::cells_lit(percent)), "{percent}%");
        for (x, _, w, _) in drawn {
            assert!(x >= capsule_left + 2.0 * WALL && x + w <= capsule_left + GAUGE_W - 2.0 * WALL);
        }
    }
    assert!(cells(0).is_empty());
}

#[test]
fn every_edge_of_the_battery_lands_on_the_art_grid() {
    assert_eq!((GAUGE_W, GAUGE_H, WALL), (15.0 * ART_PX, 9.0 * ART_PX, ART_PX));
    let mut out = Vec::new();
    draw_gauge(24.3, 400.6, gauge(at(68, Charge::Discharging)), None, HUD_INK, &mut out);
    for d in out {
        if let Draw::Rect { x, y, w, h, .. } = d {
            for v in [x, y, w, h] {
                assert_eq!(v, v.round(), "{v} is off the pixel grid");
            }
        }
    }
}

#[test]
fn no_reading_draws_nothing() {
    let mut out = Vec::new();
    draw_gauge(24.0, 400.0, gauge(None), None, HUD_INK, &mut out);
    assert!(out.is_empty());
}

fn shown(display: BatteryDisplay) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    draw_gauge(
        24.0,
        400.0,
        Gauge {
            display,
            ..gauge(at(68, Charge::Discharging))
        },
        None,
        HUD_INK,
        &mut out,
    );
    quads(&out)
}

fn is_text(q: &(f32, f32, f32, f32)) -> bool {
    (q.2 - percent_face().w as f32).abs() < 0.01
}

#[test]
fn icon_draws_the_capsule_and_no_number() {
    let icon = shown(BatteryDisplay::Icon);
    assert!(!icon.iter().any(is_text), "{icon:?}");
    let both = shown(BatteryDisplay::Both);
    let capsule: Vec<_> = both.iter().filter(|q| !is_text(q)).copied().collect();
    assert_eq!(icon, capsule);
}

#[test]
fn percentage_draws_the_number_where_the_capsule_starts() {
    let both = shown(BatteryDisplay::Both);
    let capsule_left = both
        .iter()
        .filter(|q| !is_text(q))
        .map(|q| q.0)
        .fold(f32::MAX, f32::min);
    let percent = shown(BatteryDisplay::Percent);
    assert_eq!(percent.len(), 1, "{percent:?}");
    assert!(is_text(&percent[0]));
    assert!((percent[0].0 - capsule_left).abs() < 0.01, "{percent:?}");
}

#[test]
fn the_wifi_icon_keeps_the_same_gap_after_every_display() {
    let face = (TexId::from_raw(2), 18, 14);
    for display in BatteryDisplay::ALL {
        let g = Gauge {
            display,
            ..gauge(at(68, Charge::Charging))
        };
        let mut drawn = Vec::new();
        draw_gauge(
            24.0,
            400.0,
            g,
            Some(TexId::from_raw(7)),
            HUD_INK,
            &mut drawn,
        );
        let right = quads(&drawn).iter().map(|q| q.0 + q.2).fold(0.0, f32::max);
        let mut wifi = Vec::new();
        slot_ui::draw_wifi_icon(slot_ui::Canvas::FRAMED, g, Some(face), &mut wifi);
        let left = quads(&wifi)[0].0;
        assert!(
            (left - right - 12.0).abs() <= 1.0,
            "{display:?}: the gauge ends at {right} and Wi-Fi starts at {left}"
        );
    }
}

#[test]
fn the_low_badge_only_shows_low_and_unplugged() {
    use slot_ui::{battery_low, LOW_BADGE_PERCENT};
    assert!(battery_low(at(LOW_BADGE_PERCENT, Charge::Discharging)));
    assert!(battery_low(at(3, Charge::Unknown)));
    assert!(!battery_low(at(LOW_BADGE_PERCENT + 1, Charge::Discharging)));
    assert!(!battery_low(at(4, Charge::Charging)), "a plugged console is not low");
    assert!(!battery_low(at(4, Charge::Full)));
    assert!(!battery_low(None), "no reading, no alarm");
}

#[test]
fn the_low_badge_blinks_a_second_on_a_second_off() {
    use slot_ui::{low_badge_lit, LOW_BADGE_BLINK_MS};
    assert!(low_badge_lit(0));
    assert!(low_badge_lit(LOW_BADGE_BLINK_MS - 1));
    assert!(!low_badge_lit(LOW_BADGE_BLINK_MS));
    assert!(low_badge_lit(2 * LOW_BADGE_BLINK_MS));
}

#[test]
fn the_low_badge_is_red_pixel_art_inside_its_plate() {
    use slot_ui::{draw_low_badge, low_badge_at, LOW_BADGE_H, LOW_BADGE_W};
    let (x, y) = low_badge_at();
    let mut out = Vec::new();
    draw_low_badge(x, y, &mut out);
    let all = quads(&out);
    let plate = all[0];
    assert_eq!((plate.2, plate.3), (LOW_BADGE_W, LOW_BADGE_H));
    for q in &all[1..] {
        assert!(q.0 >= plate.0 && q.1 >= plate.1, "{q:?} leaves the plate");
        assert!(q.0 + q.2 <= plate.0 + plate.2 && q.1 + q.3 <= plate.1 + plate.3, "{q:?} leaves the plate");
        for v in [q.0 - plate.0, q.1 - plate.1, q.2, q.3] {
            assert!((v / ART_PX).fract().abs() < 1e-4, "{q:?} is off the art grid");
        }
    }
    let red = out
        .iter()
        .skip(1)
        .all(|d| matches!(d, Draw::Rect { colour, .. } if colour[0] > 0.8 && colour[1] < 0.3));
    assert!(red, "the battery is drawn red");
    assert_eq!(out.len(), 1 + 5 + 1, "plate, four walls and the nub, one cell");
}

#[test]
fn the_hud_draws_the_low_badge_only_while_lit() {
    use slot_ui::{Canvas, Hud, LOW_BADGE_BLINK_MS};
    let mut hud = Hud::new();
    let mut out = Vec::new();
    hud.draw(Canvas::FRAMED, 0, &mut out);
    assert!(out.is_empty());
    hud.set_low_battery(true);
    hud.draw(Canvas::FRAMED, 0, &mut out);
    assert_eq!(out.len(), 7);
    out.clear();
    hud.draw(Canvas::FRAMED, LOW_BADGE_BLINK_MS, &mut out);
    assert!(out.is_empty(), "the off half of the blink draws nothing");
}
