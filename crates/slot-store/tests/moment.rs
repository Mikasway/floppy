use slot_store::{Core, Moment, Platform, StateRing};
use tempfile::tempdir;

const FIRST: &str = "2026-08-09_14-00-00";
const SECOND: &str = "2026-08-09_15-00-00";

#[test]
fn each_kind_keeps_its_own_and_never_touches_the_other() {
    let d = tempdir().unwrap();
    let r = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    r.keep_moment(Moment::BeforeLoad, b"load", b"p", FIRST).unwrap();
    r.keep_moment(Moment::SessionStart, b"start", b"q", FIRST).unwrap();
    r.keep_moment(Moment::SessionStart, b"later", b"r", SECOND).unwrap();
    let read = |m| r.moment(m).map(|e| (std::fs::read(e.state).unwrap(), e.stamp));
    assert_eq!(read(Moment::BeforeLoad), Some((b"load".to_vec(), FIRST.into())));
    assert_eq!(read(Moment::SessionStart), Some((b"later".to_vec(), SECOND.into())));
    let kinds: Vec<_> = r.moments().iter().map(|e| e.moment()).collect();
    assert_eq!(kinds, Moment::ALL.map(Some));
    r.remove_moment(Moment::SessionStart).unwrap();
    assert!(r.moment(Moment::SessionStart).is_none());
    assert!(r.moment(Moment::BeforeLoad).is_some());
}

#[test]
fn none_of_them_is_one_of_the_saves() {
    let d = tempdir().unwrap();
    let r = StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald");
    for moment in Moment::ALL {
        r.keep_moment(moment, b"s", b"p", FIRST).unwrap();
    }
    assert!(r.list().unwrap().is_empty());
    r.push(b"mine", b"p", SECOND).unwrap();
    assert_eq!(r.list().unwrap().iter().map(|e| e.moment()).collect::<Vec<_>>(), [None]);
}
