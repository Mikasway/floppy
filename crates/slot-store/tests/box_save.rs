#[path = "support/box_save.rs"]
mod fixture;

use slot_store::BoxSave;

#[test]
fn the_five_identified_releases_share_two_read_only_layouts() {
    for (title, generation, total_badges) in [
        (b"POKEMON RED".as_slice(), false, 8),
        (b"POKEMON BLUE".as_slice(), false, 8),
        (b"POKEMON YELLOW".as_slice(), false, 8),
        (b"POKEMON_GLDAAUE".as_slice(), true, 16),
        (b"POKEMON_SLVAAXE".as_slice(), true, 16),
    ] {
        let bytes = fixture::save(generation);
        let report = BoxSave::from_bytes(&fixture::header(title), &bytes).unwrap();
        assert_eq!(report.played_seconds, 5 * 3600 + 6 * 60 + 9);
        assert_eq!(report.badges_total, total_badges);
        assert_eq!(report.badges, if generation { 7 } else { 5 });
        assert_eq!(report.members.len(), 3);
        assert_eq!(report.members[0].name.as_deref(), Some("Cedar"));
        assert_eq!(report.members[1].level, Some(15));
        if generation {
            let extended = [bytes.as_slice(), &[0u8; 48]].concat();
            assert_eq!(
                BoxSave::from_bytes(&fixture::header(title), &extended),
                Some(report)
            );
        }
    }
}

#[test]
fn refusing_an_unknown_unsupported_or_damaged_file_never_tells_a_story() {
    for (title, generation) in [
        (b"POKEMON RED".as_slice(), false),
        (b"POKEMON_GLDAAUE".as_slice(), true),
    ] {
        let header = fixture::header(title);
        let mut bytes = fixture::save(generation);
        for size in [0, 1, 1024, 0x2d69, 0x7fff] {
            assert!(BoxSave::from_bytes(&header, &bytes[..size]).is_none());
        }
        assert!(BoxSave::from_bytes(&header[..20], &bytes).is_none());
        let mut invalid_header = header;
        invalid_header[0x14d] ^= 1;
        assert!(BoxSave::from_bytes(&invalid_header, &bytes).is_none());
        assert!(BoxSave::from_bytes(&fixture::header(b"UNKNOWN CART"), &bytes).is_none());
        bytes[0x2602] ^= 0x10;
        assert!(BoxSave::from_bytes(&header, &bytes).is_none());
    }
}

#[test]
fn arbitrary_bytes_in_a_full_sized_file_do_not_panic_or_show_data() {
    let mut state = 0x1f08_312cu32;
    let mut bytes = vec![0; 0x8000];
    let red = fixture::header(b"POKEMON RED");
    let silver = fixture::header(b"POKEMON_SLVAAXE");
    for _ in 0..96 {
        for byte in &mut bytes {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }
        assert!(BoxSave::from_bytes(&red, &bytes).is_none());
        assert!(BoxSave::from_bytes(&silver, &bytes).is_none());
    }
}
