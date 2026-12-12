use super::*;

/// Serializes tests that read or mutate the process environment /
/// real config dir — cargo runs tests in threads, so an env switch in
/// one test must not race a load() in another.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn settings_roundtrip() {
    let mut s = Settings {
        image_path: "/tmp/x.iso".into(),
        label: "TEST".into(),
        persist_gb: 4,
        badblocks: true,
        badblocks_sel: 3,
        recent_images: vec!["/tmp/x.iso".into()],
        ..Default::default()
    };
    s.locale = "ar-SA".into();
    let json = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.locale, "ar-SA");
    assert_eq!(back.image_path, "/tmp/x.iso");
    assert_eq!(back.label, "TEST");
    assert!(back.quick); // default preserved
    assert!(back.badblocks);
    assert_eq!(back.badblocks_sel, 3);
    assert_eq!(back.persist_gb, 4);
    assert!(back.list_usb_hdd);
    assert_eq!(back.recent_images.len(), 1);
}

#[test]
fn settings_hidden_options_roundtrip() {
    let s = Settings {
        extra_hashes: true,
        use_rufus_mbr: false,
        large_fat32: true,
        preserve_timestamps: true,
        persistent_log: true,
        enable_usb_debug: true,
        ..Default::default()
    };
    let json = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.locale, ""); // pre-locale settings.json still loads
    assert!(back.extra_hashes);
    assert!(!back.use_rufus_mbr); // explicit override survived
    assert!(back.large_fat32);
    assert!(back.preserve_timestamps);
    assert!(back.persistent_log);
    assert!(back.enable_usb_debug);
}

#[test]
fn settings_hidden_options_fall_back() {
    // settings.json written before the hidden settings existed: Rufus MBR
    // stays enabled (the default), everything else off
    let old = r#"{"image_path":"","label":"RUFUS","fs":"fat32","gpt":false,
            "efi_only":false,"verify":false,"quick":true,"last_device":""}"#;
    let back: Settings = serde_json::from_str(old).unwrap();
    assert!(back.use_rufus_mbr);
    assert!(!back.extra_hashes);
    assert!(!back.large_fat32);
    assert!(!back.preserve_timestamps);
    assert!(!back.persistent_log);
    assert!(!back.enable_usb_debug);
}

#[test]
fn write_log_overwrites_then_appends() {
    let p = std::env::temp_dir().join(format!(
        "rufus-linux-log-test-{}-{}.log",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let lines = vec!["Ready.".to_string(), "line two".to_string()];
    write_log_at(&p, &lines, false).unwrap();
    write_log_at(&p, &["Appended line".to_string()], true).unwrap();
    let out = std::fs::read_to_string(&p).unwrap();
    // first call overwrites, second appends (Rufus persistent-log parity)
    assert_eq!(out, "Ready.\nline two\nAppended line\n");
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn write_log_empty_lines_writes_nothing_new() {
    let p = std::env::temp_dir().join(format!(
        "rufus-linux-log-empty-{}-{}.log",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    write_log_at(&p, &[], false).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap(), "");
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn ctime_now_format() {
    // C ctime shape: "[Www Mmm dd hh:mm:ss yyyy]" with a space-padded day
    let s = ctime_now();
    assert!(s.starts_with('[') && s.ends_with(']'), "got {s}");
    let inner = &s[1..s.len() - 1];
    let parts: Vec<&str> = inner.split(' ').filter(|p| !p.is_empty()).collect();
    assert_eq!(parts.len(), 5, "got {s}");
    assert!(
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].contains(&parts[0]),
        "got {s}"
    );
    assert!(
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
            .contains(&parts[1]),
        "got {s}"
    );
    let hhmmss = parts[3].split(':').count();
    assert_eq!(hhmmss, 3, "got {s}");
    assert_eq!(parts[4].len(), 4, "got {s}");
}

#[test]
fn settings_missing_new_fields_fall_back() {
    // an old settings.json (before these options existed) still loads
    let old = r#"{"image_path":"","label":"RUFUS","fs_sel":0,"gpt":false,
            "efi_only":false,"verify":false,"quick":true,"last_device":""}"#;
    let back: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(back.persist_gb, 0);
    assert!(back.list_usb_hdd);
    assert_eq!(back.recent_images.len(), 0);
}

#[test]
fn load_falls_back_to_defaults() {
    // load() must never panic on missing/corrupt files
    let _g = ENV_LOCK.lock().unwrap();
    let s = load();
    assert_eq!(s.label, "RUFUS");
}

/// Full save()/load() round-trip through the real settings file, with
/// the XDG config dir redirected to a temp directory. No other test in
/// this binary reads the config dir, so the env switch is safe.
#[test]
fn save_load_roundtrip_in_temp_config_dir() {
    let _g = ENV_LOCK.lock().unwrap();
    let tmp = std::env::temp_dir().join(format!("rufus-linux-test-cfg-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let old = std::env::var_os("XDG_CONFIG_HOME");
    std::env::set_var("XDG_CONFIG_HOME", &tmp);
    let s = Settings {
        image_path: "/tmp/roundtrip.iso".into(),
        label: "RT".into(),
        persist_gb: 4,
        ..Default::default()
    };
    save(&s);
    let file = tmp.join("rufus-linux").join("settings.json");
    assert!(
        file.exists(),
        "save() must write settings.json under the config dir"
    );
    let loaded = load();
    assert_eq!(loaded.image_path, "/tmp/roundtrip.iso");
    assert_eq!(loaded.label, "RT");
    assert_eq!(loaded.persist_gb, 4);
    match old {
        Some(v) => std::env::set_var("XDG_CONFIG_HOME", v),
        None => std::env::remove_var("XDG_CONFIG_HOME"),
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
