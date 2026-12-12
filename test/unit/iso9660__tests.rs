use super::*;

fn file_record(name: &[u8], extent: u32, size: u32, flags: u8, su: &[u8]) -> Vec<u8> {
    // model the ECMA-119 pad byte: odd-end identifier gets one zero byte
    // before the system use area
    let name_end = 33 + name.len();
    let pad = ((name_end + 1) & !1) - name_end;
    let len = name_end + pad + su.len();
    let mut buf = vec![0u8; len];
    buf[0] = len as u8;
    buf[2..6].copy_from_slice(&extent.to_le_bytes()); // both-endian LE half
    buf[10..14].copy_from_slice(&size.to_le_bytes());
    buf[25] = flags;
    buf[32] = name.len() as u8;
    buf[33..name_end].copy_from_slice(name);
    buf[name_end + pad..].copy_from_slice(su);
    buf
}

#[test]
fn dir_record_fields() {
    // identifier length INCLUDES the ";1" version suffix
    let buf = file_record(b"BOOT.CAT;1", 37, 2048, 0, &[]);
    let rec = parse_dir_record(&buf).unwrap().unwrap();
    assert_eq!(rec.len, buf.len());
    assert_eq!(rec.extent_lba, 37);
    assert_eq!(rec.size, 2048);
    assert_eq!(rec.flags & 0x02, 0); // not a directory
    assert_eq!(iso_name_to_string(rec.name), "BOOT.CAT");
    assert!(rec.system_use.is_empty());
}

#[test]
fn dir_record_directory_flag() {
    let buf = file_record(b"BOOT;1", 100, 2048, 0x02, &[]);
    let rec = parse_dir_record(&buf).unwrap().unwrap();
    assert_eq!(rec.flags & 0x02, 0x02);
}

#[test]
fn iso_date_decoding() {
    // 2024-01-01 00:00:00 GMT (124 years after 1900)
    assert_eq!(iso_date_to_unix(&[124, 1, 1, 0, 0, 0, 0]), 1704067200);
    // the epoch itself
    assert_eq!(iso_date_to_unix(&[70, 1, 1, 0, 0, 0, 0]), 0);
    // 2000-03-01 12:34:56 stored with a +02:00 offset (8 * 15 min):
    // Unix time is UTC, so the stored local time shifts back 2 hours
    assert_eq!(iso_date_to_unix(&[100, 3, 1, 12, 34, 56, 8]), 951906896);
    // a west-of-Greenwich offset (-8 * 15 min = -2 h) shifts forward:
    // 2024-01-01 00:30 local at -02:00 = 2024-01-01 02:30 UTC
    assert_eq!(iso_date_to_unix(&[124, 1, 1, 0, 30, 0, 248]), 1704076200);
    // out-of-range month/day are clamped instead of panicking
    assert_eq!(iso_date_to_unix(&[124, 0, 0, 0, 0, 0, 0]), 1704067200);
}

#[test]
fn dir_record_carries_recording_date() {
    let mut buf = file_record(b"TEST.;1", 10, 5, 0, &[]);
    // ECMA-119 9.1.5: 2024-06-15 10:20:30 GMT
    buf[18..25].copy_from_slice(&[124, 6, 15, 10, 20, 30, 0]);
    let rec = parse_dir_record(&buf).unwrap().unwrap();
    assert_eq!(rec.rec_date, [124, 6, 15, 10, 20, 30, 0]);
    assert_eq!(iso_date_to_unix(&rec.rec_date), 1718446830);
}

#[test]
fn dir_record_dot_entries() {
    let mut dot = vec![0u8; 34];
    dot[0] = 34;
    dot[32] = 1;
    dot[33] = 0;
    assert_eq!(
        iso_name_to_string(parse_dir_record(&dot).unwrap().unwrap().name),
        "."
    );
    dot[33] = 1;
    assert_eq!(
        iso_name_to_string(parse_dir_record(&dot).unwrap().unwrap().name),
        ".."
    );
}

#[test]
fn dir_record_zero_len_ends_scan() {
    assert!(parse_dir_record(&[0u8; 8]).unwrap().is_none());
    // truncated record is an error, not silent None: a 40-byte record whose
    // 10-byte identifier runs past the record length
    let mut buf = vec![0u8; 40];
    buf[0] = 40;
    buf[32] = 10;
    assert!(parse_dir_record(&buf).is_err());
}

#[test]
fn dir_record_rr_names_after_version_suffix() {
    // NM system use entry directly after "README.;1" (9-byte identifier,
    // no pad: 33+9 is even); SUSP order: sig(2), len, ver, flags, name
    let su = [b'N', b'M', 11u8, 1, 0, b'R', b'E', b'A', b'D', b'M', b'E'];
    let buf = file_record(b"README.;1", 42, 100, 0, &su);
    let rec = parse_dir_record(&buf).unwrap().unwrap();
    assert_eq!(rec.system_use, &su[..]);
    assert_eq!(rock_ridge_name(rec.system_use).as_deref(), Some("README"));
}

#[test]
fn dir_record_rr_names_after_pad_byte() {
    // "BOOT" (4-byte identifier): 33+4 is odd -> one pad byte, then RR/NM
    // entries in SUSP order, exactly as genisoimage writes them
    let mut su = vec![b'R', b'R', 5u8, 1, 0x81];
    su.extend_from_slice(&[b'N', b'M', 9u8, 1, 0, b'b', b'o', b'o', b't']);
    let buf = file_record(b"BOOT", 30, 2048, 0x02, &su);
    let rec = parse_dir_record(&buf).unwrap().unwrap();
    assert_eq!(rec.system_use, &su[..]);
    assert_eq!(rock_ridge_name(rec.system_use).as_deref(), Some("boot"));
    assert_eq!(iso_name_to_string(rec.name), "BOOT"); // ISO fallback name
}

#[test]
fn rock_ridge_nm_single_entry() {
    let su = [b'N', b'M', 11u8, 1, 0, b'R', b'E', b'A', b'D', b'M', b'E'];
    assert_eq!(rock_ridge_name(&su).as_deref(), Some("README"));
}

#[test]
fn rock_ridge_nm_continuation_flag() {
    // RRIP bit 0 (0x01) = name continues in the next NM entry
    let su = [
        b'N', b'M', 10u8, 1, 0x01, b'l', b'o', b'n', b'g', b'-', b'N', b'M', 9u8, 1, 0x00, b'n',
        b'a', b'm', b'e',
    ];
    assert_eq!(rock_ridge_name(&su).as_deref(), Some("long-name"));
}

#[test]
fn rock_ridge_genisoimage_layout() {
    // bytes lifted from test.iso: RR then NM("boot") then PX entries
    let su = [
        b'R', b'R', 5u8, 1, 0x89, b'N', b'M', 9u8, 1, 0, b'b', b'o', b'o', b't', b'P', b'X', 44u8,
        1,
    ];
    let su: Vec<u8> = su.into_iter().chain(std::iter::repeat_n(0u8, 40)).collect();
    assert_eq!(rock_ridge_name(&su).as_deref(), Some("boot"));
}

#[test]
fn rock_ridge_no_nm_entry() {
    // PX entry (mode/links/...), no NM anywhere
    let su = vec![b'P', b'X', 36u8, 1];
    let su = su
        .into_iter()
        .chain(std::iter::repeat_n(0u8, 32))
        .collect::<Vec<u8>>();
    assert_eq!(rock_ridge_name(&su), None);
    assert_eq!(rock_ridge_name(&[]), None);
}

#[test]
fn iso_names() {
    assert_eq!(iso_name_to_string(b"README.;1"), "README.");
    assert_eq!(iso_name_to_string(b"DATA.BIN"), "DATA.BIN");
    assert_eq!(iso_name_to_string(&[0]), ".");
    assert_eq!(iso_name_to_string(&[1]), "..");
}

#[test]
fn parse_real_test_iso_uses_rr_names() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/test/test.iso");
    let Ok(mut f) = std::fs::File::open(path) else {
        return; // fixture not present; skip
    };
    let iso = parse_iso(&mut f).unwrap();
    println!("entries:");
    for e in &iso.entries {
        println!("  {:?}", e.path);
    }
    assert!(
        iso.entries.iter().any(|e| e.path == "boot/core.gz"),
        "expected Rock Ridge lowercase names (directories included)"
    );
}

/// Recording date bytes for 2026-01-01 00:00:00 UTC (years since 1900).
const TEST_DATE: [u8; 7] = [126, 1, 1, 0, 0, 0, 0];
/// Independently known epoch value for 2026-01-01T00:00:00Z.
const TEST_DATE_UNIX: i64 = 1_767_225_600;

/// ECMA-119 9.1 directory record: 34-byte header + name + system use.
/// `name` is the raw ISO identifier; `su` the Rock Ridge system-use
/// area. The even-boundary pad byte (ECMA-119 9.1.6) is inserted
/// automatically between an odd-length identifier and `su`.
fn test_dir_record(extent: u32, size: u32, flags: u8, name: &[u8], su: &[u8]) -> Vec<u8> {
    let name_end = 33 + name.len();
    let su_start = (name_end + 1) & !1;
    let mut r = vec![0u8; su_start + su.len()];
    r[0] = r.len() as u8;
    r[2..6].copy_from_slice(&extent.to_le_bytes());
    r[6..10].copy_from_slice(&extent.to_be_bytes());
    r[10..14].copy_from_slice(&size.to_le_bytes());
    r[14..18].copy_from_slice(&size.to_be_bytes());
    r[18..25].copy_from_slice(&TEST_DATE);
    r[25] = flags;
    r[28..30].copy_from_slice(&1u16.to_le_bytes());
    r[30..32].copy_from_slice(&1u16.to_be_bytes());
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
    r[su_start..].copy_from_slice(su);
    r
}

/// One RRIP "NM" entry (signature, length, version, flags, name),
/// padded to an even byte count.
fn test_nm_entry(name: &str) -> Vec<u8> {
    let mut e = vec![b'N', b'M', (5 + name.len()) as u8, 1, 0];
    e.extend_from_slice(name.as_bytes());
    if e.len() % 2 != 0 {
        e.push(0);
    }
    e
}

/// Hand-built minimal ECMA-119 image (PVD + root dir + subdir + two
/// files) read back through parse_iso/read_file/extract_file. Every
/// expected value below comes from the bytes written here or from the
/// ECMA-119 structure, never from the program's own output.
#[test]
fn parse_iso_generated_minimal_image_roundtrip() {
    const SEC: usize = 2048;

    let mut pvd = vec![0u8; SEC];
    pvd[0] = 1;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1;
    // volume identifier, space-padded per ECMA-119 8.4.4
    pvd[40..47].copy_from_slice(b"TESTISO");
    for b in &mut pvd[47..72] {
        *b = b' ';
    }
    pvd[128..130].copy_from_slice(&2048u16.to_le_bytes());
    pvd[130..132].copy_from_slice(&2048u16.to_be_bytes());
    // root directory record (34 bytes): sector 17, one sector long
    let root = test_dir_record(17, SEC as u32, 0x02, b"\x00", &[]);
    assert_eq!(root.len(), 34);
    pvd[156..190].copy_from_slice(&root);

    const README: &[u8] = b"hello rufus\n";
    const DATA: [u8; 5] = [0, 1, 2, 3, 4];

    let mut root_dir = Vec::new();
    root_dir.extend(test_dir_record(17, SEC as u32, 0x02, b"\x00", &[]));
    root_dir.extend(test_dir_record(17, SEC as u32, 0x02, b"\x01", &[]));
    root_dir.extend(test_dir_record(
        19,
        12,
        0,
        b"README.;1",
        &test_nm_entry("readme.txt"),
    ));
    root_dir.extend(test_dir_record(
        18,
        SEC as u32,
        0x02,
        b"SUB.;1",
        &test_nm_entry("sub"),
    ));

    let mut sub_dir = Vec::new();
    sub_dir.extend(test_dir_record(18, SEC as u32, 0x02, b"\x00", &[]));
    sub_dir.extend(test_dir_record(18, SEC as u32, 0x02, b"\x01", &[]));
    sub_dir.extend(test_dir_record(
        20,
        5,
        0,
        b"DATA.;1",
        &test_nm_entry("data.bin"),
    ));

    let mut img = vec![0u8; 21 * SEC];
    img[16 * SEC..17 * SEC].copy_from_slice(&pvd);
    img[17 * SEC..18 * SEC][..root_dir.len()].copy_from_slice(&root_dir);
    img[18 * SEC..19 * SEC][..sub_dir.len()].copy_from_slice(&sub_dir);
    img[19 * SEC..19 * SEC + README.len()].copy_from_slice(README);
    img[20 * SEC..20 * SEC + DATA.len()].copy_from_slice(&DATA);

    let mut cur = std::io::Cursor::new(img);
    let iso = parse_iso(&mut cur).unwrap();
    assert_eq!(iso.volume_id, "TESTISO");
    assert_eq!(iso.logical_block_size, 2048);
    // No El Torito boot descriptor in this image
    assert_eq!(iso.boot_catalog_lba, None);
    assert_eq!(iso.entries.len(), 3);
    let readme = iso
        .entries
        .iter()
        .find(|e| e.path == "readme.txt")
        .expect("readme.txt entry");
    assert!(!readme.is_dir);
    assert_eq!(readme.extent_lba, 19);
    assert_eq!(readme.size, 12);
    assert_eq!(readme.mtime, TEST_DATE_UNIX);
    let sub = iso
        .entries
        .iter()
        .find(|e| e.path == "sub")
        .expect("sub entry");
    assert!(sub.is_dir);
    assert_eq!(sub.extent_lba, 18);
    let data = iso
        .entries
        .iter()
        .find(|e| e.path == "sub/data.bin")
        .expect("sub/data.bin entry");
    assert_eq!(data.extent_lba, 20);
    assert_eq!(data.size, 5);
    assert_eq!(data.mtime, TEST_DATE_UNIX);

    let mut out = Vec::new();
    read_file(&mut cur, readme, &mut out).unwrap();
    assert_eq!(out, README);
    let tmp = std::env::temp_dir().join(format!("rufus-linux-test-iso-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let dest = tmp.join("extracted-readme.txt");
    assert_eq!(extract_file(&mut cur, readme, &dest).unwrap(), 12);
    assert_eq!(std::fs::read(&dest).unwrap(), README);
    let _ = std::fs::remove_dir_all(&tmp);
    let mut sec = [0u8; SEC];
    read_sector_at(&mut cur, 16, &mut sec).unwrap();
    assert_eq!(&sec[1..6], b"CD001");
}
