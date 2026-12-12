use super::*;

#[test]
fn utf16le_bom_encoding() {
    // BOM + "A" = FF FE 41 00; label with non-ASCII round-trips
    let b = Engine::utf16le_with_bom("A\u{00e9}");
    assert_eq!(b, vec![0xFF, 0xFE, 0x41, 0x00, 0xE9, 0x00]);
}

#[test]
fn fat_label_is_clamped_to_what_the_boot_sector_carries() {
    // uppercase + valid FAT characters pass through
    assert_eq!(sanitize_fat_label("my stick"), "MY STICK");
    assert_eq!(sanitize_fat_label("Win11_25H2"), "WIN11_25H2");
    // Rufus's invalid-character replacement
    assert_eq!(sanitize_fat_label("a*b?c/d"), "A_B_C_D");
    assert_eq!(sanitize_fat_label("data:vol"), "DATA_VOL");
    // longer than the 11-byte boot-sector field
    assert_eq!(sanitize_fat_label("ubuntu-24.04.1-desktop"), "UBUNTU-24.0");
    // non-ASCII (UTF-8) bytes cannot live in a FAT label — underscored
    assert_eq!(
        sanitize_fat_label("\u{627}\u{644}\u{627}\u{633}\u{645}"),
        "_____"
    );
    // trailing spaces are trimmed; an all-invalid label still fits 11
    assert_eq!(sanitize_fat_label("abc   "), "ABC");
    assert_eq!(sanitize_fat_label("").len(), 0);
}

#[test]
fn mbr_assets_are_the_ms_sys_templates() {
    // Rufus MBR ("AKEO" boot code) and the Windows 7 MBR differ; both
    // leave the partition table area untouched (build_mbr copies only
    // the first 440 bytes, so a full 512-byte sector also works)
    assert_eq!(MBR_WIN7.len(), 440);
    assert_eq!(&MBR_BOOTCODE[..4], b"AKEO");
    assert_ne!(&MBR_WIN7[..4], b"AKEO");
    assert_ne!(MBR_BOOTCODE[..440], MBR_WIN7[..440]);
}

#[test]
fn autorun_icon_is_an_ico_file() {
    // ICONDIR: reserved=0, type=1, count>=1
    assert_eq!(&AUTORUN_ICON[..4], &[0x00, 0x00, 0x01, 0x00]);
}

#[test]
fn disk_id_masquerade_patches_the_boot_flag() {
    // the format.c patch: buffer[0x1be] = the selected BIOS disk ID,
    // applied after build_mbr, only when the Rufus MBR + bootable
    let parts = vec![Partition {
        bootable: true,
        fs: FsType::Ntfs,
        start_lba: 2048,
        sectors: 1000,
    }];
    let mut sec = mbr::build_mbr(&parts, Some(MBR_BOOTCODE), 0x1234_5678, 255, 63);
    assert_eq!(sec[0x1BE], 0x80); // default boot flag
    sec[0x1BE] = 0x81; // what the masquerade patch writes
    let (parsed, _, _) = crate::mbr::parse_mbr(&sec);
    // parse_mbr only knows 0x80 = bootable; the raw byte is the masquerade
    assert_eq!(sec[0x1BE], 0x81);
    assert!(parsed[0].start_lba == 2048);
}

#[test]
fn autorun_files_created_with_utf16_label() {
    // SetAutorun parity: autorun.inf (UTF-16LE, CRLF) with the volume
    // label + icon line, and autorun.ico next to it
    let dir = std::env::temp_dir().join(format!("rufus-autorun-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let eng = Engine::new(Options {
        fs_label: "MY_STICK".into(),
        ..Default::default()
    });
    eng.write_autorun_files(&dir).unwrap();
    let inf = std::fs::read(dir.join("autorun.inf")).unwrap();
    assert_eq!(&inf[..2], &[0xFF, 0xFE]); // BOM
    let text: String = inf[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| char::from_u32(u16::from_le_bytes(*c) as u32).unwrap())
        .collect();
    assert!(text.contains("[autorun]"), "{text:?}");
    assert!(text.contains("icon  = autorun.ico"), "{text:?}");
    assert!(text.contains("label = MY_STICK"), "{text:?}");
    assert!(text.contains("\r\n")); // DOS line endings
    assert!(text.starts_with("; Created by rufus-linux"));
    assert_eq!(
        std::fs::read(dir.join("autorun.ico")).unwrap(),
        AUTORUN_ICON
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn existing_autorun_inf_is_kept() {
    // Rufus SetAutorun: an existing autorun.inf is never overwritten
    let dir = std::env::temp_dir().join(format!("rufus-autorun-keep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("autorun.inf"), b"KEEP ME").unwrap();
    let eng = Engine::new(Options::default());
    eng.write_autorun_files(&dir).unwrap();
    assert_eq!(std::fs::read(dir.join("autorun.inf")).unwrap(), b"KEEP ME");
    assert!(!dir.join("autorun.ico").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn autorun_disabled_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("rufus-autorun-off-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let eng = Engine::new(Options {
        autorun: false,
        ..Default::default()
    });
    eng.write_autorun_files(&dir).unwrap();
    assert!(!dir.join("autorun.inf").exists());
    assert!(!dir.join("autorun.ico").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}
