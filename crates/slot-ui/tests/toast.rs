use slot_store::{GbColors, GbPalette};
use slot_ui::{
    toast_face, toast_face_text, toast_rect, Canvas, Draw, Hud, HudKind, Icon, QuickRow, TexId,
    Toast, ALARM_BAND_H, OUT_H, OUT_W, PLATE_H,
};

#[test]
fn saving_and_loading_say_which_one_happened() {
    assert_eq!(Toast::StateSaved.text(), "State Saved");
    assert_eq!(Toast::StateLoaded.text(), "State Loaded");
}

#[test]
fn the_link_shortcut_on_the_wrong_core_says_to_switch() {
    assert_eq!(Toast::NeedsGpsp.text(), "Please switch to gpSP");
    let f = toast_face(Toast::NeedsGpsp);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn a_link_that_needs_mgba_says_to_switch_to_it() {
    assert_eq!(Toast::NeedsMgba.text(), "Please switch to mGBA");
    let f = toast_face(Toast::NeedsMgba);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn a_cart_gpsp_cannot_link_says_there_is_no_link() {
    assert_eq!(Toast::NoLink.text(), "No link support");
    assert_eq!(Toast::NoWifi.text(), "This device has no Wi-Fi");
    let f = toast_face(Toast::NoLink);
    assert!(f.rgba.chunks(4).any(|p| p[3] > 0), "the banner is blank");
}

#[test]
fn the_link_ending_says_who_ended_it() {
    assert_eq!(Toast::LinkEnded.text(), "Link ended");
    assert_eq!(Toast::PeerEnded.text(), "Your friend unplugged");
}

#[test]
fn the_banner_says_what_happened_and_never_what_is_on_screen() {
    let all = Toast::all();
    const FIXED: usize = 94;
    for (index, toast) in all.iter().enumerate() {
        assert_eq!(toast.index(), index, "wrong face for {toast:?}");
    }
    assert_eq!(
        all[..FIXED],
        [
            Toast::StateSaved,
            Toast::StateLoaded,
            Toast::StateLoadedNoWayBack,
            Toast::StateWaits,
            Toast::OldestStateLost,
            Toast::GameReset,
            Toast::ShotCaptured,
            Toast::ShotFailed,
            Toast::NeedsGpsp,
            Toast::NeedsMgba,
            Toast::NoLink,
            Toast::NoWifi,
            Toast::LinkEnded,
            Toast::PeerEnded,
            Toast::BiosMismatch,
            Toast::ColourOn,
            Toast::ColourOff,
            Toast::ShaderOff,
            Toast::ShaderLcd3x,
            Toast::ShaderGrid,
            Toast::ShaderDot,
            Toast::ShaderSimpletex,
            Toast::ShaderShimmerless,
            Toast::CardUnwritable,
            Toast::CardRepair,
            Toast::CardRepairCharge,
            Toast::SaveMissing,
            Toast::CardRepaired,
            Toast::CardRepairFailed,
            Toast::Forgotten,
            Toast::Collection,
            Toast::KidUnlocked,
            Toast::TintOff,
            Toast::TintLow,
            Toast::TintMedium,
            Toast::TintHigh,
            Toast::FilterCrisp,
            Toast::FilterSharp,
            Toast::FilterSmooth,
            Toast::FilterScanlines,
            Toast::FilterCrt,
            Toast::FilterLcd,
            Toast::FilterLcdPsp,
            Toast::PictureFit,
            Toast::PictureFill,
            Toast::Finished,
            Toast::ToTry,
            Toast::Playing,
            Toast::OnHold,
            Toast::NoStatus,
            Toast::CheatOn,
            Toast::CheatOff,
            Toast::SyncLinked,
            Toast::SyncBadCode,
            Toast::SyncNotFound,
            Toast::SyncDone,
            Toast::SyncNothing,
            Toast::SyncFailed,
            Toast::SyncWaits,
            Toast::SyncUnlinked,
            Toast::RaSignInFailed,
            Toast::RaSignOutFailed,
            Toast::CableLoose,
            Toast::ConnectionLost,
            Toast::CableLooseSafe,
            Toast::ConnectionLostSafe,
            Toast::PeerEndedSafe,
            Toast::SaveUndone,
            Toast::LoadUndone,
            Toast::ResetUndone,
            Toast::SaveNotChanged,
            Toast::SavePutBack,
            Toast::NoCopies,
            Toast::SaveOfChd,
            Toast::SaveNotKnown,
            Toast::SaveTooBig,
            Toast::DescriptionClosed,
            Toast::OnlyCopy,
            Toast::StateProtected,
            Toast::StateUnprotected,
            Toast::ProtectedFull,
            Toast::FilterOldTvLow,
            Toast::FilterOldTvMedium,
            Toast::FilterOldTvHigh,
            Toast::FilterClearPixelsLow,
            Toast::FilterClearPixelsMedium,
            Toast::FilterClearPixelsHigh,
            Toast::HardcoreBlocked,
            Toast::HardcoreNext,
            Toast::HardcoreFresh,
            Toast::ReactiveEased,
            Toast::RewindStopped,
            Toast::StateSaving,
            Toast::StateLoading,
        ],
        "a banner was added or dropped: every face is uploaded by its place in this list"
    );
    let palettes = GbColors::all().count();
    assert_eq!(palettes, 49);
    assert_eq!(
        all[FIXED..FIXED + palettes],
        GbColors::all().map(Toast::Palette).collect::<Vec<_>>()[..],
        "the palette banners do not follow the fixed ones in palette order"
    );
    assert_eq!(
        all[FIXED + palettes..],
        QuickRow::ALL
            .into_iter()
            .filter(|r| r.binds())
            .map(Toast::Duplicate)
            .collect::<Vec<_>>()[..],
        "the duplicate warnings do not follow the palettes in row order"
    );
    for (i, t) in all.iter().enumerate() {
        assert_eq!(t.index(), i, "{t:?} does not answer to its own place");
        let f = toast_face(*t);
        assert!(
            f.rgba.chunks(4).any(|p| p[3] > 0),
            "{t:?} rastered to a blank banner"
        );
    }
}

#[test]
fn no_toast_is_shrunk_to_fit_its_box() {
    let rows = |t: Toast| {
        let f = toast_face(t);
        let (w, h) = (f.w as usize, f.h as usize);
        let ink = |x: usize, y: usize| f.rgba[(y * w + x) * 4 + 3] > 0;
        let mut from = 0;
        if t.icon().is_some() {
            let cols: Vec<usize> = (0..w).filter(|x| (0..h).any(|y| ink(*x, y))).collect();
            let gap = cols
                .windows(2)
                .position(|p| p[1] - p[0] > 3)
                .expect("no icon gap");
            from = cols[gap + 1];
        }
        let inked: Vec<usize> = (0..h).filter(|y| (from..w).any(|x| ink(x, *y))).collect();
        let first = *inked.first().expect("the banner is blank");
        let last = *inked.last().expect("the banner is blank");
        (first, last)
    };
    let (top, bottom) = rows(Toast::StateSaved);
    let one_line = |t: &Toast| !t.alarm() && t.second().is_none();
    for t in Toast::all().into_iter().filter(one_line) {
        let (a, b) = rows(t);
        assert!(
            a.abs_diff(top) <= 1 && b.abs_diff(bottom) <= 1,
            "{t:?} sits on rows {a}..{b} where the others sit on {top}..{bottom}, so it was shrunk to fit"
        );
    }
}

#[test]
fn a_toast_fades_on_the_same_curve_as_the_bar() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    assert!(h.toast_visible(2_499));
    assert!(!h.toast_visible(2_500));
}

#[test]
fn saying_the_same_thing_twice_re_shows_it_rather_than_stacking() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::StateSaved, 2_400);
    assert_eq!(h.said(3_400), Some(Toast::StateSaved), "it did not re-show");
    assert_eq!(h.said(3_900), None, "it never faded");
}

#[test]
fn a_second_banner_replaces_the_first() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 1_000);
    h.toast(Toast::LinkEnded, 1_100);
    assert_eq!(h.said(1_200), Some(Toast::LinkEnded));
}

#[test]
fn a_toast_is_centred() {
    let (x, _, w, _) = toast_rect(Canvas::FRAMED, Toast::StateSaved);
    assert_eq!(x + w / 2.0, OUT_W as f32 / 2.0);
}

#[test]
fn a_toast_carries_its_own_halo() {
    let f = toast_face(Toast::StateSaved);
    let dark = f
        .rgba
        .chunks(4)
        .any(|p| p[3] > 0 && p[0] < 0x40 && p[1] < 0x40 && p[2] < 0x40);
    assert!(dark, "there is nothing dark behind the type");
}

#[test]
fn a_toast_sits_in_the_plate_band_and_is_backed_by_it() {
    let mut h = Hud::new();
    h.toast(Toast::StateSaved, 0);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut out);

    let plate = out
        .iter()
        .find(|d| matches!(d, Draw::Rect { w, .. } if *w == OUT_W as f32))
        .expect("the toast has nothing to be read against");
    let Draw::Rect { colour, h: ph, .. } = plate else {
        unreachable!()
    };
    assert!(colour[3] > 0.6, "the plate is too faint to give contrast");
    assert!((*ph - PLATE_H).abs() < 0.01, "the plate is not the band");

    let (_, y, _, th) = toast_rect(Canvas::FRAMED, Toast::StateSaved);
    assert!(
        y >= 0.0 && y + th <= PLATE_H,
        "the toast at {y} is outside the band"
    );
}

#[test]
fn a_toast_takes_the_band_from_the_bar() {
    let mut h = Hud::new();
    h.show(HudKind::Volume, 50, false, 0);
    let mut bar_only = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut bar_only);
    let bars = bar_only.len();

    h.toast(Toast::StateSaved, 0);
    let mut both = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut both);
    assert!(
        both.len() < bars,
        "the bar is still drawn underneath the toast"
    );
}

#[test]
fn a_palette_banner_names_the_palette_without_its_boot_combo() {
    let p = GbPalette::parse("GBC Dark Green →A").unwrap();
    assert_eq!(
        Toast::Palette(GbColors::Palette(p)).text(),
        "GBC Dark Green"
    );
    assert_eq!(Toast::Palette(GbColors::Auto).text(), "Auto");
}

fn band(h: &Hud, now: u64) -> Option<(f32, f32, [f32; 4])> {
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, now, &mut out);
    out.iter().rev().find_map(|d| match d {
        Draw::Rect {
            y, w, h, colour, ..
        } if *w == OUT_W as f32 && *h == ALARM_BAND_H => Some((*y, *h, *colour)),
        _ => None,
    })
}

#[test]
fn the_card_alarm_stays_up_until_it_is_cleared() {
    let mut h = Hud::new();
    h.set_alarm(true, 1_000);
    assert!(
        band(&h, 3_600_000).is_some(),
        "the alarm went away by itself"
    );
    h.set_alarm(false, 3_600_001);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 3_600_002, &mut out);
    assert!(out.is_empty(), "the alarm outlived a write that landed");
}

#[test]
fn the_card_alarm_is_a_red_band_across_the_middle_that_pulses() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    let (y, bh, bright) = band(&h, 0).expect("no alarm band");
    let middle = OUT_H as f32 / 2.0;
    assert!(
        (y + bh / 2.0 - middle).abs() < 0.5,
        "the band is not centred"
    );
    assert!(
        bright[0] > 2.0 * bright[1] && bright[0] > 2.0 * bright[2],
        "{bright:?} is not red"
    );
    let (_, _, dim) = band(&h, 250).unwrap();
    assert!(
        dim[0] < bright[0] - 0.2,
        "the band did not pulse: {bright:?} then {dim:?}"
    );
}

#[test]
fn a_second_failure_does_not_restart_the_pulse() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    h.set_alarm(true, 250);
    let mut fresh = Hud::new();
    fresh.set_alarm(true, 0);
    assert_eq!(band(&h, 500), band(&fresh, 500));
}

#[test]
fn the_card_alarm_text_is_large_and_inside_its_band() {
    let alarm = toast_face(Toast::CardUnwritable);
    let toast = toast_face(Toast::StateSaved);
    assert!(alarm.h > toast.h && alarm.w > toast.w);
    let (x, y, w, th) = toast_rect(Canvas::FRAMED, Toast::CardUnwritable);
    let top = (OUT_H as f32 - ALARM_BAND_H) / 2.0;
    assert!(
        y >= top && y + th <= top + ALARM_BAND_H,
        "the alarm text overhangs its band"
    );
    assert_eq!(x + w / 2.0, OUT_W as f32 / 2.0);
}

#[test]
fn the_card_alarm_is_drawn_over_the_volume_bar() {
    let mut h = Hud::new();
    h.set_alarm(true, 0);
    h.show(HudKind::Volume, 50, false, 1_000);
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 1_100, &mut out);
    let alarm = out
        .iter()
        .position(|d| matches!(d, Draw::Rect { h, .. } if *h == ALARM_BAND_H))
        .expect("the bar hid the alarm");
    assert!(alarm > 0, "the bar was not drawn under the alarm");
    assert!(
        out[alarm + 1..]
            .iter()
            .all(|d| matches!(d, Draw::Tex { .. })),
        "something was drawn over the alarm band"
    );
}

#[test]
fn the_card_alarm_says_what_failed_and_what_it_costs() {
    assert_eq!(Toast::CardUnwritable.text(), "Can't write to SD card");
    assert_eq!(
        Toast::CardUnwritable.detail(),
        Some("Progress is not being saved")
    );
    assert_eq!(Toast::StateSaved.detail(), None);
}

#[test]
fn the_card_alarm_inks_both_of_its_lines() {
    let f = toast_face(Toast::CardUnwritable);
    let inked = |rows: std::ops::Range<u32>| {
        rows.into_iter()
            .any(|y| (0..f.w).any(|x| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x80))
    };
    let half = f.h / 2;
    assert!(inked(0..half), "the first line is blank");
    assert!(inked(half + 8..f.h), "the second line is blank");
}

#[test]
fn a_card_that_can_be_repaired_says_how() {
    assert!(Toast::CardRepair.alarm());
    assert_eq!(Toast::CardRepair.text(), Toast::CardUnwritable.text());
    assert_eq!(
        Toast::CardRepair.detail(),
        Some("Press SELECT + START to repair")
    );
    assert!(!Toast::CardRepaired.alarm());
    assert!(!Toast::CardRepairFailed.alarm());
}

#[test]
fn the_alarm_band_carries_the_banner_it_was_given() {
    let ids: Vec<TexId> = (0..Toast::all().len()).map(TexId::from_raw).collect();
    let alarm_tex = |h: &Hud| {
        let mut out = Vec::new();
        h.draw(Canvas::FRAMED, 0, &mut out);
        out.iter().find_map(|d| match d {
            Draw::Tex { tex, .. } => Some(*tex),
            _ => None,
        })
    };
    let mut h = Hud::new();
    h.set_toasts(ids.clone());
    h.set_alarm(true, 0);
    assert_eq!(alarm_tex(&h), Some(ids[Toast::CardUnwritable.index()]));
    h.set_alarm_toast(Toast::CardRepair);
    assert_eq!(alarm_tex(&h), Some(ids[Toast::CardRepair.index()]));
}

#[test]
fn the_repair_prompt_line_keeps_every_word() {
    let f = slot_ui::menu_detail_face("Floppy restarts when it is done.");
    let inked: Vec<bool> = (0..f.w as usize)
        .map(|x| (0..f.h as usize).any(|y| f.rgba[(y * f.w as usize + x) * 4 + 3] > 0))
        .collect();
    let first = inked.iter().position(|i| *i).expect("blank line");
    let last = inked.iter().rposition(|i| *i).unwrap();
    let mut gaps = 0;
    let mut run = 0;
    for i in &inked[first..=last] {
        if *i {
            if run >= 7 {
                gaps += 1;
            }
            run = 0;
        } else {
            run += 1;
        }
    }
    assert_eq!(gaps + 1, 6, "the line kept {} of its 6 words", gaps + 1);
}

#[test]
fn a_repair_result_stays_up_longer_than_a_toast() {
    for t in [Toast::CardRepaired, Toast::CardRepairFailed] {
        let mut h = Hud::new();
        h.toast(t, 1_000);
        assert!(h.toast_visible(6_999), "{t:?} went before it could be read");
        assert!(!h.toast_visible(7_000), "{t:?} never went");
    }
}

#[test]
fn the_shot_toast_says_screenshot_captured_beside_a_camera() {
    assert_eq!(Toast::ShotCaptured.text(), "Screenshot Captured");
    assert_eq!(Toast::ShotCaptured.icon(), Some(Icon::Camera));
    let f = toast_face(Toast::ShotCaptured);
    let beside = toast_face(Toast::Duplicate(QuickRow::ScSave));
    assert_eq!(
        (f.w, f.h),
        (beside.w, beside.h),
        "the camera is not laid out beside the words"
    );
    let warning = f
        .rgba
        .chunks(4)
        .any(|p| p[3] > 0xc0 && p[0] > 0xf0 && (0xa0..0xd0).contains(&p[1]) && p[2] < 0x50);
    assert!(!warning, "the camera is inked like a warning");
}

#[test]
fn a_failed_shot_says_so_beside_the_alert() {
    assert_eq!(Toast::ShotFailed.text(), "Screenshot Failed");
    assert_eq!(Toast::ShotFailed.icon(), Some(Icon::Alert));
}

fn ink_bands(f: &slot_ui::CartFace) -> Vec<(u32, u32, u32)> {
    let lit = |x: u32, y: u32| {
        let p = &f.rgba[((y * f.w + x) * 4) as usize..][..4];
        p[3] > 0x80 && p[0] > 0x80
    };
    let mut bands = Vec::new();
    let mut open: Option<u32> = None;
    for y in 0..=f.h {
        let inked = y < f.h && (0..f.w).any(|x| lit(x, y));
        match (inked, open) {
            (true, None) => open = Some(y),
            (false, Some(top)) => {
                let cols: Vec<u32> = (0..f.w)
                    .filter(|x| (top..y).any(|yy| lit(*x, yy)))
                    .collect();
                bands.push((
                    top,
                    y - top,
                    cols.last().unwrap() - cols.first().unwrap() + 1,
                ));
                open = None;
            }
            _ => {}
        }
    }
    bands
}

#[test]
fn a_short_toast_stays_on_one_line() {
    let f = toast_face_text(Toast::Collection, "Added 2 to Pokemon");
    assert_eq!(ink_bands(&f).len(), 1, "{:?}", ink_bands(&f));
}

#[test]
fn a_long_toast_wraps_onto_two_even_lines_at_full_size() {
    let short = ink_bands(&toast_face(Toast::StateSaved));
    let f = toast_face_text(
        Toast::Collection,
        "Removed from A Very Long Collection Name",
    );
    let bands = ink_bands(&f);
    assert_eq!(bands.len(), 2, "{bands:?}");
    for (_, h, _) in &bands {
        assert_eq!(
            *h, short[0].1,
            "a wrapped line was shrunk: {bands:?} against {short:?}"
        );
    }
    let (a, b) = (bands[0].2, bands[1].2);
    assert!(
        a.min(b) * 10 >= a.max(b) * 6,
        "the lines are {a} and {b} px wide"
    );
}

#[test]
fn a_lost_link_says_what_dropped() {
    assert_eq!(Toast::CableLoose.text(), "The cable came loose");
    assert_eq!(Toast::ConnectionLost.text(), "Lost the connection");
    for t in [Toast::CableLoose, Toast::ConnectionLost, Toast::PeerEnded] {
        assert_eq!(t.second(), None, "{t:?} vouches for a save nobody checked");
        let safe = t.with_save_safe();
        assert_eq!(safe.text(), t.text());
        assert_eq!(safe.second(), Some("Your save is safe"));
    }
    assert_eq!(Toast::LinkEnded.with_save_safe(), Toast::LinkEnded);
    assert_eq!(Toast::BiosMismatch.with_save_safe(), Toast::BiosMismatch);
}

#[test]
fn the_safe_line_sits_whole_under_the_cause_at_full_size() {
    let short = ink_bands(&toast_face(Toast::StateSaved));
    for t in [Toast::CableLoose, Toast::ConnectionLost, Toast::PeerEnded] {
        let cause = ink_bands(&toast_face(t));
        assert_eq!(cause.len(), 1, "{t:?} alone: {cause:?}");
        let bands = ink_bands(&toast_face(t.with_save_safe()));
        assert_eq!(bands.len(), 2, "{t:?}: {bands:?}");
        assert_eq!(bands[0].2, cause[0].2, "{t:?}: the cause was cut or joined");
        assert_eq!(bands[1].2, bands_of_the_safe_line(), "{t:?}");
        for (_, h, w) in &bands {
            assert_eq!(*h, short[0].1, "{t:?}: a line was shrunk: {bands:?}");
            assert!(*w <= 400, "{t:?}: a line is {w} px wide");
        }
    }
}

fn bands_of_the_safe_line() -> u32 {
    ink_bands(&toast_face_text(Toast::Collection, "Your save is safe"))[0].2
}

#[test]
fn a_toast_is_set_the_size_of_the_shelf_title() {
    let toast = ink_bands(&toast_face(Toast::StateSaved))[0].1;
    let heading = slot_ui::heading_text_face("State Saved", true);
    let title = ink_bands(&slot_ui::CartFace {
        rgba: heading.rgba,
        w: heading.w,
        h: heading.h,
    })[0]
        .1;
    assert_eq!(toast, title);
}

#[test]
fn a_two_line_toast_deepens_the_band_to_hold_it() {
    let mut h = Hud::new();
    h.set_toasts((0..Toast::all().len()).map(TexId::from_raw).collect());
    h.toast_saying(
        Toast::Collection,
        "Removed from A Very Long Collection Name",
        0,
    );
    let mut out = Vec::new();
    h.draw(Canvas::FRAMED, 0, &mut out);
    let band = out
        .iter()
        .find_map(|d| match d {
            Draw::Rect { w, h, .. } if *w == OUT_W as f32 => Some(*h),
            _ => None,
        })
        .unwrap();
    let (y, th) = out
        .iter()
        .find_map(|d| match d {
            Draw::Tex { y, h, .. } => Some((*y, *h)),
            _ => None,
        })
        .unwrap();
    assert!(band > PLATE_H, "the band stayed {band} px");
    assert!(
        y >= 0.0 && y + th <= band,
        "the toast at {y}+{th} spills out of a {band} px band"
    );
}

#[test]
fn an_edit_heading_is_set_the_size_of_a_toast() {
    let toast = ink_bands(&toast_face(Toast::StateSaved))[0].1;
    let heading = slot_ui::heading_text_face("State Saved", false);
    let set = ink_bands(&slot_ui::CartFace {
        rgba: heading.rgba,
        w: heading.w,
        h: heading.h,
    })[0]
        .1;
    assert_eq!(set, toast);
}

#[test]
fn the_kid_mode_unlock_toast_stays_on_one_line() {
    let f = toast_face(Toast::KidUnlocked);
    assert_eq!(ink_bands(&f).len(), 1, "{:?}", ink_bands(&f));
    assert_eq!(Toast::KidUnlocked.text(), "Kid Mode is off until restart");
}

#[test]
fn the_lcd_shader_toast_says_lcd_on_every_panel() {
    assert_eq!(Toast::ShaderLcd3x.text(), "Shader: LCD");
}

#[test]
fn the_card_alarm_names_the_file_and_the_cause_inside_its_band() {
    let long = "The Legend of Zelda A Link to the Past and Four Swords Collection.sav";
    for toast in [Toast::CardUnwritable, Toast::CardRepair] {
        let plain = toast_face(toast);
        let short = slot_ui::alarm_face(toast, Some(("Emerald.sav", "card full")));
        let face = slot_ui::alarm_face(toast, Some((long, "card full")));
        let (_, y, w, h) = slot_ui::alarm_rect(Canvas::FRAMED, toast, true);
        assert_eq!((face.w as f32, face.h as f32), (w, h));
        assert!(face.h > plain.h);
        let top = (OUT_H as f32 - ALARM_BAND_H) / 2.0;
        assert!(y >= top && y + h <= top + ALARM_BAND_H, "outside the band");
        let inked = |f: &slot_ui::CartFace| {
            let on = |x: u32| {
                (plain.h..f.h).any(|y| f.rgba[((y * f.w + x) * 4 + 3) as usize] > 0x80)
            };
            (0..f.w).filter(|x| on(*x)).count()
        };
        assert!(inked(&short) > 0, "the line is blank");
        assert!(inked(&face) > inked(&short));
        let same = slot_ui::alarm_face(toast, Some((long, "read only")));
        assert_ne!(face.rgba, same.rgba, "a long name hid the cause");
    }
}

/// The player knows the game, not its files; a dot in its name is no file's.
#[test]
fn the_card_alarm_names_the_game_and_never_its_file() {
    let said = |file| slot_ui::alarm_face(Toast::CardUnwritable, Some((file, "don't turn off"))).rgba;
    let game = said("Emerald");
    assert!(said("Emerald.sav") == game && said("Emerald.state") == game, "the file shows");
    assert!(said("Dr. Mario.sav") == said("Dr. Mario") && said("Dr. Mario") != said("Dr"), "the name is cut");
    assert!(said(".sav") == said(""), "a file with no game has no line of its own");
}

/// With no file to name, the cause has the line for itself: no dot, no colon before it.
#[test]
fn the_card_alarm_says_the_cause_alone_when_no_file_is_named() {
    let font = slot_ui::text::label_font().unwrap();
    let cause = "card removed";
    let plain = toast_face(Toast::CardUnwritable);
    let face = slot_ui::alarm_face(Toast::CardUnwritable, Some(("", cause)));
    let on = |x: &u32| {
        (plain.h..face.h).any(|y| face.rgba[((y * face.w + x) * 4 + 3) as usize] > 0x80)
    };
    let inked: Vec<u32> = (0..face.w).filter(on).collect();
    let line = slot_ui::lettering::fit_verbatim(font, cause, f32::MAX, 1, 20.0, 20.0);
    let whole = slot_ui::lettering::width(font, &line, &line.lines[0]);
    let drawn = (inked[inked.len() - 1] - inked[0]) as f32;
    assert!((drawn - whole).abs() <= 6.0, "{drawn} px of ink for {whole}");
}
