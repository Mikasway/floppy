//! A core given inside another loses without a word what the outer one does not hand on: the
//! trait has an answer of its own for it.

const TRAIT: &str = include_str!("../../slot-retro/src/core.rs");
const WRAPPERS: [(&str, &str); 2] = [
    ("Tracked", include_str!("../../slot-achievements/src/core.rs")),
    ("CoreSave", include_str!("../src/core_save.rs")),
];

/// The functions of the block that `head` opens.
fn functions(source: &str, head: &str) -> Vec<String> {
    let block = source.lines().skip_while(|line| !line.starts_with(head)).skip(1);
    block
        .take_while(|line| *line != "}")
        .filter_map(|line| line.strip_prefix("    fn ")?.split('(').next())
        .map(str::to_string)
        .collect()
}

#[test]
fn a_wrapped_core_is_handed_everything_the_trait_asks() {
    let asked = functions(TRAIT, "pub trait RetroCore");
    assert!(asked.len() > 30 && asked.iter().any(|name| name == "option_cheats"), "{asked:?}");
    for (wrapper, source) in WRAPPERS {
        let given = functions(source, &format!("impl RetroCore for {wrapper} "));
        let lost: Vec<_> = asked.iter().filter(|name| !given.contains(name)).collect();
        assert!(lost.is_empty(), "{wrapper} does not hand on {lost:?}");
    }
}
