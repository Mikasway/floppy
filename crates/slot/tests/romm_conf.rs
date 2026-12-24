use slot::romm::{Protocol, RommConf, ROMM_CONF};

fn root() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn full() -> RommConf {
    RommConf {
        protocol: Protocol::Http,
        server: "nas.local".into(),
        port: Some(8080),
        self_signed: true,
        client_id: "abc123".into(),
        device_id: Some("dev-1".into()),
        token: Some("rmm_secret".into()),
    }
}

#[test]
fn round_trips_every_field() {
    let dir = root();
    full().save(dir.path()).unwrap();
    assert_eq!(RommConf::load(dir.path()), full());
}

#[test]
fn missing_file_is_a_default_conf() {
    let dir = root();
    let conf = RommConf::load(dir.path());
    assert_eq!(conf, RommConf::default());
    assert_eq!(conf.protocol, Protocol::Https);
    assert!(!conf.paired());
}

#[test]
fn origin_omits_a_blank_port() {
    let conf = RommConf {
        server: "romm.example.com".into(),
        ..RommConf::default()
    };
    assert_eq!(conf.origin(), "https://romm.example.com");
}

#[test]
fn origin_keeps_a_port() {
    let conf = RommConf {
        protocol: Protocol::Http,
        server: "nas.local".into(),
        port: Some(8080),
        ..RommConf::default()
    };
    assert_eq!(conf.origin(), "http://nas.local:8080");
}

#[test]
fn origin_strips_a_typed_scheme_slashes_and_path() {
    for typed in [
        "https://romm.example.com/",
        "HTTP://romm.example.com",
        "romm.example.com///",
        "  romm.example.com/library/roms ",
        "https://romm.example.com/?a=1",
    ] {
        let conf = RommConf {
            server: typed.into(),
            ..RommConf::default()
        };
        assert_eq!(conf.origin(), "https://romm.example.com", "{typed}");
    }
    let conf = RommConf {
        server: "http://nas.local/".into(),
        port: Some(8080),
        ..RommConf::default()
    };
    assert_eq!(conf.origin(), "https://nas.local:8080");
}

#[test]
fn unpair_keeps_the_connection_settings() {
    let mut conf = full();
    assert!(conf.paired());
    conf.unpair();
    assert!(!conf.paired());
    assert_eq!(conf.device_id, None);
    assert_eq!(conf.token, None);
    assert_eq!(conf.server, "nas.local");
    assert_eq!(conf.port, Some(8080));
    assert!(conf.self_signed);
    assert_eq!(conf.client_id, "abc123");
}

// A conf saved without an id draws one from /dev/urandom, which only the console's Linux and the
// other Unix hosts have: there is no such file to read on Windows.
#[cfg(unix)]
#[test]
fn client_id_stays_stable_once_written() {
    let dir = root();
    let conf = RommConf {
        server: "romm.example.com".into(),
        ..RommConf::default()
    };
    conf.save(dir.path()).unwrap();
    let first = RommConf::load(dir.path()).client_id;
    assert_eq!(first.len(), 32);
    assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    conf.save(dir.path()).unwrap();
    assert_eq!(RommConf::load(dir.path()).client_id, first);
    let mut edited = RommConf::load(dir.path());
    edited.server = "other".into();
    edited.save(dir.path()).unwrap();
    assert_eq!(RommConf::load(dir.path()).client_id, first);
    assert!(dir.path().join(ROMM_CONF).exists());
}

#[test]
fn a_value_that_is_not_one_plain_line_is_refused_and_the_file_kept() {
    let dir = root();
    full().save(dir.path()).unwrap();
    let long = "x".repeat(5000);
    for bad in ["a\nserver=b", "a\rb", "a\0b", "a\tb", long.as_str()] {
        let with = |set: fn(&mut RommConf, String)| {
            let mut conf = full();
            set(&mut conf, bad.to_string());
            conf
        };
        for (field, conf) in [
            ("server", with(|c, v| c.server = v)),
            ("client_id", with(|c, v| c.client_id = v)),
            ("device_id", with(|c, v| c.device_id = Some(v))),
            ("token", with(|c, v| c.token = Some(v))),
        ] {
            let head: String = bad.chars().take(12).collect();
            assert!(conf.save(dir.path()).is_err(), "{field} took {head:?}");
            assert_eq!(RommConf::load(dir.path()), full(), "{field} {head:?}");
        }
    }
}

#[test]
fn a_token_as_long_as_servers_make_them_is_kept() {
    let dir = root();
    let mut conf = full();
    conf.token = Some("t".repeat(2048));
    conf.save(dir.path()).unwrap();
    assert_eq!(RommConf::load(dir.path()), conf);
}

#[test]
fn a_repeated_line_never_replaces_the_first() {
    let dir = root();
    full().save(dir.path()).unwrap();
    let path = dir.path().join(ROMM_CONF);
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("protocol=https\nserver=other\nport=1\nself_signed=false\n");
    text.push_str("client_id=other\ndevice_id=other\ntoken=other\n");
    std::fs::write(&path, text).unwrap();
    assert_eq!(RommConf::load(dir.path()), full());
}

#[test]
fn a_value_that_would_not_read_back_the_same_is_refused() {
    let dir = root();
    full().save(dir.path()).unwrap();
    for bad in ["", " ", " t", "t ", "\u{a0}t", "t\u{2003}"] {
        for id in [true, false] {
            let mut conf = full();
            match id {
                true => conf.device_id = Some(bad.into()),
                false => conf.token = Some(bad.into()),
            }
            assert!(conf.save(dir.path()).is_err(), "{bad:?} {id}");
            assert_eq!(RommConf::load(dir.path()), full(), "{bad:?} {id}");
        }
    }
}

#[test]
fn a_line_that_could_not_be_saved_is_not_read() {
    let dir = root();
    let long = "x".repeat(5000);
    for bad in ["a\tb", long.as_str()] {
        full().save(dir.path()).unwrap();
        let path = dir.path().join(ROMM_CONF);
        let text = std::fs::read_to_string(&path).unwrap();
        let id = format!("client_id={}", full().client_id);
        assert!(text.contains(&id));
        std::fs::write(&path, text.replace(&id, &format!("client_id={bad}"))).unwrap();
        let mut conf = RommConf::load(dir.path());
        assert_eq!(conf.client_id, "");
        assert_eq!(conf.token, full().token);
        conf.unpair();
        conf.save(dir.path()).unwrap();
        let saved = RommConf::load(dir.path());
        assert!(!saved.paired());
        assert_eq!(saved.client_id.len(), 32);
    }
}
