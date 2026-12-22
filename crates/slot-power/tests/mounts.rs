use std::path::Path;

/// The kernel writes a space as `\040` and a backslash as `\134`.
#[test]
fn a_mount_point_with_a_space_is_found() {
    let mounts = "/dev/root / ext4 rw 0 0\n\
        /dev/sda1 /media/My\\040SD\\134card vfat ro,noatime 0 0\n";
    let card = Path::new("/media/My SD\\card");
    let m = slot_power::card_mount_in(mounts, card).unwrap();
    assert_eq!(m.device, "/dev/sda1");
    assert_eq!(m.point, card);
    assert!(slot_power::read_only_in(mounts, card));
}

/// Nothing but what the kernel writes is decoded.
#[test]
fn a_mount_point_with_a_stray_backslash_is_left_as_it_is() {
    for odd in [
        "/media/a\\04",
        "/media/a\\999",
        "/media/a\\",
        "/media/é\\0é",
    ] {
        let mounts = format!("/dev/sda1 {odd} vfat rw 0 0\n");
        let m = slot_power::card_mount_in(&mounts, Path::new(odd)).unwrap();
        assert_eq!(m.point, Path::new(odd));
    }
}
