//! The NAS copy leaves from the shelf, where no game has ever lit its picture.

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use common::{boot, connect, tmp_root_with_carts};
use slot::app::App;

/// The copy writes its book before it calls the NAS. Nothing listens at this address.
fn set_up(root: &Path) {
    let conf = r#"{"address":"https://127.0.0.1:1/dav","username":"","password":""}"#;
    std::fs::write(root.join("Config/nas.conf"), conf).unwrap();
}

fn copy_starts(a: &mut App, root: &Path, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        let t = a.now();
        a.tick_ms(t + 16);
        if root.join("Config/nas-copy.json").exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn a_copy_leaves_from_the_shelf_before_any_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = boot(d.path());
    set_up(d.path());
    connect(&mut a);
    assert!(!a.game_ready());
    assert!(copy_starts(&mut a, d.path(), Duration::from_secs(5)));
}
