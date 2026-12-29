//! The RetroAchievements hash of a PlayStation disc and how long it took:
//! `disc_hash "/mnt/sdcard/Games/PS1/Game.chd"`. It reads the disc and writes nothing.
use std::path::Path;
use std::time::Instant;

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: disc_hash <disc>...");
        std::process::exit(2);
    }
    let mut failed = false;
    for path in paths {
        let started = Instant::now();
        let hash = slot_achievements::disc_hash(Path::new(&path));
        let ms = started.elapsed().as_millis();
        failed |= hash.is_err();
        match hash {
            Ok(hash) => println!("{hash}  {ms} ms  {path}"),
            Err(error) => println!("error: {error}  {ms} ms  {path}"),
        }
    }
    std::process::exit(i32::from(failed));
}
