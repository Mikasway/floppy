use slot_store::{SeriesChecks, FINISHED_CHECK};

fn file(root: &std::path::Path) -> std::path::PathBuf {
    root.join("Config").join("series.txt")
}

#[test]
fn no_file_means_nothing_ticked() {
    let d = tempfile::tempdir().unwrap();
    let checks = SeriesChecks::read(d.path());
    assert!(checks.lines().is_empty());
    assert!(!checks.is_checked(FINISHED_CHECK));
    assert!(!checks.is_checked("Mario"));
}

#[test]
fn a_tick_is_written_one_name_a_line() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    assert!(checks.toggle("Zelda"));
    assert!(checks.toggle(FINISHED_CHECK));
    checks.write(d.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(file(d.path())).unwrap(),
        "Zelda\nFinished Games\n"
    );
    let back = SeriesChecks::read(d.path());
    assert!(back.is_checked("Zelda"));
    assert!(back.is_checked(FINISHED_CHECK));
}

#[test]
fn an_unknown_line_is_kept_when_the_file_is_rewritten() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), "Some Future Series\n  Mario  \n\nMario\n").unwrap();
    let mut checks = SeriesChecks::read(d.path());
    assert_eq!(checks.lines(), ["Some Future Series", "Mario"]);
    assert!(!checks.toggle("Mario"));
    assert!(checks.toggle("Castlevania"));
    checks.write(d.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(file(d.path())).unwrap(),
        "Some Future Series\nCastlevania\n"
    );
}

#[test]
fn unticking_everything_leaves_an_empty_file_and_no_temporary() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.toggle("Kirby");
    checks.write(d.path()).unwrap();
    checks.toggle("Kirby");
    checks.write(d.path()).unwrap();
    assert_eq!(std::fs::read_to_string(file(d.path())).unwrap(), "");
    let left: Vec<_> = std::fs::read_dir(d.path().join("Config"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, ["series.txt"]);
}

#[test]
fn nothing_ticked_and_no_file_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    SeriesChecks::default().write(d.path()).unwrap();
    assert!(!file(d.path()).exists());
}

#[test]
fn a_line_that_is_not_utf8_costs_only_itself() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), b"Mario\nPok\xe9mon\nZelda\n").unwrap();
    let checks = SeriesChecks::read(d.path());
    assert!(checks.is_checked("Mario"));
    assert!(checks.is_checked("Zelda"));
    assert_eq!(checks.lines().len(), 3);
}

#[test]
fn an_overlong_line_is_dropped() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), format!("{}\nKirby\n", "x".repeat(300))).unwrap();
    assert_eq!(SeriesChecks::read(d.path()).lines(), ["Kirby"]);
}

#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    let d = tempfile::tempdir().unwrap();
    // A folder where the file should be: there, but not readable as a file.
    std::fs::create_dir_all(file(d.path())).unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.toggle("Mario");
    assert!(checks.write(d.path()).is_err());
    assert!(file(d.path()).is_dir());
}
