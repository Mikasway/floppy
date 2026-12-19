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
    assert!(checks.write(d.path()).is_err(), "an altered file is never written over");
    assert_eq!(std::fs::read(file(d.path())).unwrap(), b"Mario\nPok\xe9mon\nZelda\n");
}

#[test]
fn an_overlong_line_is_dropped() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), format!("{}\nKirby\n", "x".repeat(300))).unwrap();
    let checks = SeriesChecks::read(d.path());
    assert_eq!(checks.lines(), ["Kirby"]);
    assert!(checks.write(d.path()).is_err());
}

#[test]
fn a_file_past_the_size_cap_is_read_in_part_and_never_written_over() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let mut body = String::from("Mario\n");
    while body.len() < 300 * 1024 {
        body.push_str("Padding Series Name Here\n");
    }
    std::fs::write(file(d.path()), &body).unwrap();
    let mut checks = SeriesChecks::read(d.path());
    assert!(checks.is_checked("Mario"));
    assert!(checks.lines().iter().all(|l| l == "Mario" || l == "Padding Series Name Here"));
    checks.toggle("Zelda");
    assert!(checks.write(d.path()).is_err());
    assert_eq!(std::fs::read_to_string(file(d.path())).unwrap(), body);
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

#[test]
fn no_file_and_finished_marks_tick_finished_without_writing() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(true);
    assert!(checks.is_checked(FINISHED_CHECK));
    assert!(!file(d.path()).exists(), "the migration writes nothing");
}

#[test]
fn an_untick_after_the_migration_holds_after_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(true);
    assert!(!checks.toggle(FINISHED_CHECK));
    checks.write(d.path()).unwrap();
    assert_eq!(std::fs::read_to_string(file(d.path())).unwrap(), "");
    let mut again = SeriesChecks::read(d.path());
    again.migrate(true);
    assert!(!again.is_checked(FINISHED_CHECK));
}

#[test]
fn a_tick_after_the_migration_writes_finished_too() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(true);
    checks.toggle("Zelda");
    checks.write(d.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(file(d.path())).unwrap(),
        "Finished Games\nZelda\n"
    );
}

#[test]
fn an_empty_file_means_no_migration() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), "").unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(true);
    assert!(!checks.is_checked(FINISHED_CHECK));
}

#[test]
fn no_finished_marks_means_no_migration() {
    let d = tempfile::tempdir().unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(false);
    assert!(!checks.is_checked(FINISHED_CHECK));
    checks.write(d.path()).unwrap();
    assert!(!file(d.path()).exists());
}

#[test]
fn an_unreadable_file_is_never_migrated_nor_written() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(file(d.path()), b"Pok\xe9mon\n").unwrap();
    let mut checks = SeriesChecks::read(d.path());
    checks.migrate(true);
    assert!(!checks.is_checked(FINISHED_CHECK));
    checks.toggle("Zelda");
    assert!(checks.write(d.path()).is_err());
    assert_eq!(std::fs::read(file(d.path())).unwrap(), b"Pok\xe9mon\n");
}
