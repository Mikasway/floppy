use slot_store::{game_key, group_series, release_year, series_of, Series};

/// Names of the series found, and each one's games as "CONSOLE/title", in order.
fn listed(games: &[(&str, &str)]) -> Vec<(&'static str, Vec<String>)> {
    group_series(games.iter().copied())
        .into_iter()
        .map(|Series { name, games: list }| {
            let titles = list
                .iter()
                .map(|g| format!("{}/{}", games[g.index].0, games[g.index].1))
                .collect();
            (name, titles)
        })
        .collect()
}

#[test]
fn zelda_titles_in_every_shape_are_zelda() {
    for title in [
        "Legend of Zelda, The - Link's Awakening (France)",
        "Legend of Zelda, The (Europe)",
        "Zelda II - The Adventure of Link (Europe)",
        "Legend of Zelda, The - A Link to the Past & Four Swords (Europe) (En,Fr,De,Es,It)",
        "Legend of Zelda, The - Spirit Tracks (Europe) (En,Fr,De,Es,It) (Rev 1)",
    ] {
        assert_eq!(series_of(title), Some("The Legend of Zelda"), "{title}");
    }
}

#[test]
fn the_trailing_article_tags_case_and_accents_do_not_change_the_key() {
    let key = "legendofzeldalinksawakening";
    assert_eq!(
        game_key("Legend of Zelda, The - Link's Awakening (France)"),
        key
    );
    assert_eq!(
        game_key("The Legend of Zelda - Link's Awakening (USA, Europe) [!]"),
        key
    );
    assert_eq!(
        game_key("LEGEND OF ZELDA, THE - LINK'S AWAKENING (Rev 1)"),
        key
    );
    assert_eq!(
        game_key("Pokémon Fire Black V1.3"),
        game_key("Pokemon Fire Black V1.3")
    );
    assert_eq!(
        game_key("Pokemon - Version Rouge (France) (SGB Enhanced)"),
        "pokemonversionrouge"
    );
}

#[test]
fn roman_numerals_and_spacing_do_not_change_the_key() {
    assert_eq!(
        game_key("Mega Man II (Europe)"),
        game_key("Mega Man 2 (Europe)")
    );
    assert_eq!(
        game_key("Final Fantasy VII (France) (Disc 1)"),
        "finalfantasy7"
    );
    assert_eq!(game_key("Final Fantasy VII (France)"), "finalfantasy7");
    assert_eq!(
        game_key("Megaman - Battle Network 3 - Blue Version (Europe)"),
        game_key("Mega Man Battle Network 3 - Blue Version (USA)")
    );
    // X stays a letter: Mega Man X is not Mega Man 10.
    assert_eq!(game_key("Mega Man X (Europe)"), "megamanx");
    assert_eq!(
        game_key("Lunar - Silver Star Story Complete - Disc 2"),
        "lunarsilverstarstorycomplete"
    );
}

#[test]
fn final_fantasy_includes_games_attached_by_hand() {
    for title in [
        "Crisis Core - Final Fantasy VII (France)",
        "Final Fantasy VII Crisis Core (EU)",
        "Crystal Defenders (EU) [NPEH-00017]",
        "Dissidia 012 - Duodecim Final Fantasy [EU]",
        "Mystic Quest Legend (France)",
        "Final Fantasy I & II - Dawn of Souls (Europe) (En,Fr,De,Es,It)",
        "Final Fantasy Anthology - European Edition - Final Fantasy IV (Europe, Australia)",
    ] {
        assert_eq!(series_of(title), Some("Final Fantasy"), "{title}");
    }
    // The Game Boy "Mystic Quest" is the first Mana game, not Final Fantasy.
    assert_eq!(series_of("Mystic Quest (France)"), Some("Mana"));
    assert_eq!(series_of("Secret of Mana 2"), Some("Mana"));
}

#[test]
fn pokemon_with_or_without_the_accent() {
    for title in [
        "Pokemon - Version Rouge (France) (SGB Enhanced)",
        "Pokémon Unbound v2.1.1.1 (French v0.1)",
        "Pokemon Mystery Dungeon - Red Rescue Team (Europe) (En,Fr,De,Es,It)",
        "Pokemon - Version Argent SoulSilver (France)",
    ] {
        assert_eq!(series_of(title), Some("Pokémon"), "{title}");
    }
}

#[test]
fn mega_man_in_every_spelling() {
    for title in [
        "Mega Man - Dr. Wily's Revenge (Europe)",
        "Megaman Zero 2 (Europe)",
        "Megaman & Bass (Europe)",
        "Mega Man X2 (Europe)",
        "Mega Man - Maverick Hunter X (Europe)",
    ] {
        assert_eq!(series_of(title), Some("Mega Man"), "{title}");
    }
}

#[test]
fn mario_wario_and_yoshi_split_by_the_longest_keyword() {
    assert_eq!(
        series_of("Super Mario Land 2 - 6 Golden Coins (USA, Europe) (Rev 2)"),
        Some("Mario")
    );
    assert_eq!(
        series_of("Mario & Luigi - Partners in Time (0297) (EU)"),
        Some("Mario")
    );
    assert_eq!(series_of("Super Princess Peach (0444) (EU)"), Some("Mario"));
    assert_eq!(
        series_of("Super Mario World 2 - Yoshi's Island (Europe) (En,Fr,De)"),
        Some("Mario")
    );
    assert_eq!(
        series_of("Wario Land - Super Mario Land 3 (World)"),
        Some("Wario")
    );
    assert_eq!(series_of("Yoshi's Island DS (0716) (EU)"), Some("Yoshi"));
    assert_eq!(
        series_of("Yoshi Touch & Go (Europe) (En,Fr,De,Es,It)"),
        Some("Yoshi")
    );
}

#[test]
fn keywords_only_match_whole_words() {
    for title in [
        "Marionette Handler (Japan)",
        "Megamind - Ultimate Showdown (Europe)",
        "Dokapon - Monster Hunter! (Europe) (En,Fr,De)",
        "Kingsley's Adventure (Europe) (En,Fr,De,Es,It,Nl,Sv,No,Da,Fi)",
        "Legend (Europe)",
        "Contradiction (Europe)",
        "Crocodile Dundee (Europe)",
        "Sonic Blast Man (USA)",
        "Sonic Blast Man II (USA)",
        "Sonic Wings Special (Europe)",
        "Lunar Pool (USA)",
        "Lunar Ball (Japan)",
        "Lunar Lander (Europe)",
        "Driver License Trainer DS (Japan)",
        "Tetris Attack (USA, Europe) (Rev 1) (SGB Enhanced)",
    ] {
        assert_eq!(series_of(title), None, "{title}");
    }
}

#[test]
fn neo_geo_romsets_join_their_series() {
    assert_eq!(series_of("mslug"), Some("Metal Slug"));
    assert_eq!(series_of("mslugx"), Some("Metal Slug"));
    assert_eq!(series_of("Metal Slug Advance (Europe)"), Some("Metal Slug"));
    assert_eq!(series_of("neogeo"), None);
    assert!(release_year("NEOGEO", "mslug").is_some());
}

#[test]
fn lego_games_go_to_lego_and_mario_crossovers_to_mario() {
    for title in [
        "LEGO Star Wars II - The Original Trilogy (Europe) (En,Fr,De,Es,It,Da)",
        "LEGO Harry Potter - Years 5-7 (Europe) (En,Fr,De,Es,It,Da)",
        "LEGO Batman - The Videogame (Europe) (En,Fr,De,Es,It,Da)",
    ] {
        assert_eq!(series_of(title), Some("LEGO"), "{title}");
    }
    assert_eq!(series_of("Mario & Wario (Japan)"), Some("Mario"));
    assert_eq!(series_of("Mario vs. Donkey Kong (Europe)"), Some("Mario"));
    assert_eq!(series_of("Final Fantasy Adventure (USA)"), Some("Mana"));
}

#[test]
fn reference_titles_match_the_python_build_script() {
    // tools/series/parity.txt is checked by `build_years.py --self-test` too.
    let mut checked = 0;
    for line in include_str!("../../../tools/series/parity.txt").lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split('\t');
        let title = cols.next().unwrap();
        let key = cols.next().unwrap_or("");
        let series = cols.next().filter(|s| !s.is_empty());
        assert_eq!(game_key(title), key, "{title}");
        assert_eq!(series_of(title), series, "{title}");
        checked += 1;
    }
    assert!(checked >= 20);
}

#[test]
fn release_years_by_console() {
    // Ranges, not exact years, so a refresh of the table does not break the test.
    let zelda = release_year("NES", "Legend of Zelda, The (Europe)").unwrap();
    let zelda2 = release_year("nes", "Zelda II - The Adventure of Link (Europe)").unwrap();
    assert!((1986..=1988).contains(&zelda) && zelda <= zelda2);
    let diamant = release_year("NDS", "Pokemon - Version Diamant (France) (Rev 5)").unwrap();
    assert!((2006..=2007).contains(&diamant));
    let ff7 = release_year("PS1", "Final Fantasy VII (France) (Disc 2)").unwrap();
    assert!((1997..=1998).contains(&ff7));
    // A Game Boy game kept with the Color ones still finds its year.
    assert_eq!(
        release_year("GBC", "Legend of Zelda, The - Link's Awakening (France)"),
        release_year("GB", "Legend of Zelda, The - Link's Awakening (France)")
    );
    assert!(release_year("GB", "Legend of Zelda, The - Link's Awakening (France)").is_some());
    assert_eq!(release_year("SNES", "Legend of Zelda, The (Europe)"), None);
    assert_eq!(release_year("XYZ", "Legend of Zelda, The (Europe)"), None);
}

#[test]
fn the_discs_of_one_game_count_once_and_the_m3u_stands_for_them() {
    let games = [
        ("PS1", "Final Fantasy IX (France) (Disc 1)"),
        ("PS1", "Final Fantasy IX (France) (Disc 2)"),
        ("PS1", "Final Fantasy IX (France) (Disc 3)"),
        ("PS1", "Final Fantasy IX (France) (Disc 4)"),
        ("PS1", "Final Fantasy IX (France)"),
        ("PS1", "Final Fantasy VII (France) (Disc 1)"),
        ("PS1", "Final Fantasy VII (France) (Disc 2)"),
        ("PS1", "Final Fantasy VII (France)"),
        ("PS1", "Driver 2 - Back on the Streets (France) (Disc 1)"),
        ("PS1", "Driver 2 - Back on the Streets (France) (Disc 2)"),
    ];
    assert_eq!(
        listed(&games),
        vec![(
            "Final Fantasy",
            vec![
                "PS1/Final Fantasy VII (France)".to_string(),
                "PS1/Final Fantasy IX (France)".to_string(),
            ]
        )]
    );
}

#[test]
fn without_an_m3u_the_first_disc_stands_for_the_game() {
    let games = [
        ("PS1", "Syphon Filter 2 (France) (Disc 2) (Rev 1)"),
        ("PS1", "Syphon Filter 2 (France) (Disc 1) (Rev 1)"),
        ("PS1", "Syphon Filter (Europe, Australia)"),
        ("PS1", "Syphon Filter (France)"),
    ];
    let found = group_series(games.iter().copied());
    assert_eq!(found.len(), 1);
    let picked: Vec<&str> = found[0].games.iter().map(|g| games[g.index].1).collect();
    assert_eq!(
        picked,
        [
            "Syphon Filter (Europe, Australia)",
            "Syphon Filter 2 (France) (Disc 1) (Rev 1)"
        ]
    );
}

#[test]
fn a_demo_or_unlicensed_dump_never_stands_for_the_game() {
    let games = [
        ("PS1", "Final Fantasy IX (Europe) (Demo)"),
        ("PS1", "Final Fantasy IX (France)"),
        ("NES", "Tetris (USA) (Unl)"),
        ("NES", "Tetris (Europe)"),
        ("GB", "Tetris (World) (Rev 1)"),
        ("PS1", "Final Fantasy VII (France)"),
    ];
    let found = listed(&games);
    assert_eq!(
        found[0].1,
        [
            "PS1/Final Fantasy VII (France)",
            "PS1/Final Fantasy IX (France)"
        ]
    );
    assert_eq!(
        found[1].1,
        ["NES/Tetris (Europe)", "GB/Tetris (World) (Rev 1)"]
    );
}

#[test]
fn a_game_in_both_gb_and_gbc_folders_counts_once() {
    let games = [
        ("GB", "Legend of Zelda, The - Link's Awakening (France)"),
        ("GBC", "Legend of Zelda, The - Link's Awakening (France)"),
        ("NES", "Legend of Zelda, The (Europe)"),
    ];
    assert_eq!(group_series(games.iter().copied())[0].games.len(), 2);
}

#[test]
fn games_sort_by_year_and_unknown_years_come_last() {
    let games = [
        ("GBA", "Pokemon - Version Emeraude (France)"),
        ("NDS", "Pokemon - Version Diamant (France) (Rev 5)"),
        ("GBA", "Pokémon Unbound v2.1.1.1 (French v0.1)"),
        ("GBA", "Pokemon - Version Rubis (France)"),
        ("GB", "Pokemon - Version Rouge (France) (SGB Enhanced)"),
    ];
    let found = group_series(games.iter().copied());
    let years: Vec<Option<u16>> = found[0].games.iter().map(|g| g.year).collect();
    let known: Vec<u16> = years.iter().map_while(|y| *y).collect();
    assert!(known.windows(2).all(|w| w[0] <= w[1]), "{years:?}");
    assert!(
        years[known.len()..].iter().all(Option::is_none),
        "{years:?}"
    );
    let order = listed(&games).remove(0).1;
    let at = |t: &str| order.iter().position(|o| o == t).unwrap();
    assert!(
        at("GB/Pokemon - Version Rouge (France) (SGB Enhanced)")
            < at("GBA/Pokemon - Version Rubis (France)")
    );
    assert!(
        at("GBA/Pokemon - Version Rubis (France)")
            < at("NDS/Pokemon - Version Diamant (France) (Rev 5)")
    );
    // A fan hack has no year: it comes last.
    assert_eq!(order[4], "GBA/Pokémon Unbound v2.1.1.1 (French v0.1)");
}

#[test]
fn only_series_of_two_games_or_more_are_listed_sorted_by_name() {
    let games = [
        ("GB", "Batman - The Video Game (World)"),
        ("SNES", "Super Metroid (Europe) (En,Fr,De)"),
        ("NES", "Metroid (Europe)"),
        ("NES", "Zelda II - The Adventure of Link (Europe)"),
        ("NES", "Legend of Zelda, The (Europe)"),
        ("NES", "Mega Man 2 (Europe)"),
        ("GB", "Mega Man II (Europe)"),
        ("SNES", "Mega Man X (Europe)"),
        ("NEOGEO", "neogeo"),
    ];
    let found = listed(&games);
    let names: Vec<&str> = found.iter().map(|(n, _)| *n).collect();
    // "The Legend of Zelda" sorts under L.
    assert_eq!(names, ["The Legend of Zelda", "Mega Man", "Metroid"]);
    assert_eq!(
        found[0].1,
        [
            "NES/Legend of Zelda, The (Europe)",
            "NES/Zelda II - The Adventure of Link (Europe)"
        ]
    );
    assert_eq!(found[1].1.len(), 3);
}

#[test]
fn an_empty_library_has_no_series() {
    assert_eq!(group_series(std::iter::empty()), vec![]);
}
