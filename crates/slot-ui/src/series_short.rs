//! What players call the series whose whole name does not fit the header beside a trophy counter
//! of "200 / 200" on a 640 wide canvas. Said the same in every language, as the series' names are.

/// By the name `series.txt` gives them, the longest first: the header takes the first that fits.
const SHORT_NAMES: [(&str, &[&str]); 17] = [
    ("The Legend of Zelda", &["Zelda"]),
    ("Final Fantasy", &["FF"]),
    ("Ghosts 'n Goblins", &["Ghosts"]),
    ("Professor Layton", &["Layton"]),
    ("The Legend of Heroes", &["Legend of Heroes", "Heroes"]),
    ("Shin Megami Tensei", &["Megami Tensei"]),
    ("Alone in the Dark", &["Alone"]),
    ("Crash Bandicoot", &["Crash"]),
    ("Grand Theft Auto", &["GTA"]),
    ("The Lord of the Rings", &["Lord of the Rings", "LOTR"]),
    ("CT Special Forces", &["Special Forces"]),
    ("Teenage Mutant Ninja Turtles", &["TMNT"]),
    ("The King of Fighters", &["King of Fighters"]),
    ("Samurai Shodown", &["Samurai"]),
    ("Sonic the Hedgehog", &["Sonic"]),
    ("Ecco the Dolphin", &["Ecco"]),
    ("Valkyria Chronicles", &["Valkyria"]),
];

pub(crate) fn short_names(series: &str) -> &'static [&'static str] {
    SHORT_NAMES
        .iter()
        .find(|(name, _)| *name == series)
        .map_or(&[], |(_, short)| short)
}
