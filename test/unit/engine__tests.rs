use super::*;

/// Layout helper with Rufus-typical geometry (63 sectors/track).
fn compute(
    disk_sectors: u64,
    uefi_ntfs_sectors: u64,
    persist_sectors: u64,
    compat_sectors: u64,
    gpt: bool,
) -> crate::error::Result<Layout> {
    compute_layout(
        disk_sectors,
        LayoutReq {
            part_start_lba: 2048,
            uefi_ntfs_sectors,
            persist_sectors,
            compat_sectors,
            track_sectors: 63,
            align_sectors: 2048,
            gpt,
        },
    )
}

#[test]
fn layout_plain_main_partition() {
    // 8 GiB disk, no extras: main ends 1 MiB before the disk end
    let l = compute(16_777_216, 0, 0, 0, false).unwrap();
    assert_eq!(l.part_end_lba, 16_777_216 - 2048);
    assert_eq!(l.uefi_ntfs_start, 0);
    assert_eq!(l.persist_start, 0);
    assert_eq!(l.persist_len, 0);
    assert_eq!(l.compat_start, 0);
}

#[test]
fn layout_uefi_ntfs_only() {
    // uefi-ntfs image = 1 MiB = 2048 sectors at the tail
    let l = compute(16_777_216, 2048, 0, 0, false).unwrap();
    assert_eq!(l.uefi_ntfs_start, 16_777_216 - 2048 - 2048);
    assert_eq!(l.part_end_lba, l.uefi_ntfs_start - 1);
    assert_eq!(l.persist_len, 0);
}

#[test]
fn layout_persist_only_no_underflow() {
    // regression: persist without UEFI:NTFS used to underflow (0 - 1)
    let l = compute(16_777_216, 0, 262_144, 0, false).unwrap();
    assert_eq!(l.persist_start + l.persist_len, 16_777_216 - 2048);
    assert_eq!(l.persist_len, 262_144);
    assert_eq!(l.part_end_lba, l.persist_start - 1);
    assert!(l.part_end_lba > 2048);
}

#[test]
fn layout_persist_and_uefi_ntfs() {
    let l = compute(16_777_216, 2048, 262_144, 0, false).unwrap();
    // from the end backwards: [uefi-ntfs][persist][main]
    assert_eq!(l.uefi_ntfs_start, 16_777_216 - 2048 - 2048 - 262_144);
    assert_eq!(l.persist_start + l.persist_len, l.uefi_ntfs_start);
    assert_eq!(l.persist_len, 262_144);
    assert_eq!(l.part_end_lba, l.persist_start - 1);
    // all three regions tile the disk without overlap
    assert!(l.part_end_lba < l.persist_start);
    assert!(l.persist_start + l.persist_len <= l.uefi_ntfs_start);
}

#[test]
fn layout_too_small_device_bails() {
    assert!(compute(4096, 0, 0, 0, false).is_err());
    // 4 MiB disk cannot hold a 512 MiB persistence partition
    assert!(compute(8192, 0, 262_144, 0, false).is_err());
}

#[test]
fn layout_compat_partition_at_disk_end_mbr() {
    // Rufus XP_COMPAT: one 63-sector track at the very end, floor-aligned
    // to a track boundary, main partition shrunk right below it
    let l = compute(16_777_216, 0, 0, 63, false).unwrap();
    assert_eq!(l.compat_start, (16_777_216 - 63) / 63 * 63);
    assert_eq!(l.compat_start % 63, 0, "track-aligned");
    // the partition never reaches past the end of the disk (≤ 1 track slack)
    assert!(l.compat_start + 63 <= 16_777_216);
    assert_eq!(l.part_end_lba, l.compat_start - 1);
    assert!(l.part_end_lba > 2048);
}

#[test]
fn layout_compat_partition_gpt_keeps_backup_area() {
    // GPT: the 33-sector backup header/entries area stays above the compat
    // partition, like Rufus's last_offset -= 33 sectors
    let l = compute(16_777_216, 0, 0, 63, true).unwrap();
    let usable_end = 16_777_216 - 33;
    assert_eq!(l.compat_start, (usable_end - 63) / 63 * 63);
    assert!(l.compat_start + 63 <= usable_end);
    assert_eq!(l.part_end_lba, l.compat_start - 1);
}

#[test]
fn layout_compat_with_persistence_and_uefi_ntfs() {
    // from the end backwards: [compat][UEFI:NTFS][persistence][main]
    let l = compute(16_777_216, 2048, 262_144, 63, false).unwrap();
    assert_eq!(l.compat_start % 63, 0);
    assert!(l.compat_start + 63 <= 16_777_216);
    // persistence and UEFI:NTFS stack up right below the compat partition
    assert_eq!(l.persist_start + l.persist_len, l.uefi_ntfs_start);
    assert!(l.uefi_ntfs_start < l.compat_start);
    assert_eq!(l.part_end_lba, l.persist_start - 1);
}

#[test]
fn layout_compat_with_uefi_ntfs_only() {
    // NTFS + old-BIOS fixes: UEFI:NTFS ends right below the compat partition
    let l = compute(16_777_216, 2048, 0, 63, false).unwrap();
    assert_eq!(l.uefi_ntfs_start, (l.compat_start - 2048) / 2048 * 2048);
    assert_eq!(l.part_end_lba, l.uefi_ntfs_start - 1);
}

#[test]
fn layout_4kn_geometry_matches_512_at_same_byte_offsets() {
    // same 8 GiB device expressed in 4096-byte sectors: every LBA is
    // 1/8 of the 512-byte count, so byte offsets come out identical
    let l4k = compute_layout(
        16_777_216 / 8,
        LayoutReq {
            part_start_lba: 2048 / 8,
            uefi_ntfs_sectors: 2048 / 8,
            persist_sectors: 262_144 / 8,
            compat_sectors: 0,
            track_sectors: 63 * 512 / 4096,
            align_sectors: 2048 / 8,
            gpt: false,
        },
    )
    .unwrap();
    let l512 = compute(16_777_216, 2048, 262_144, 0, false).unwrap();
    // end LBAs are inclusive, so compare the exclusive byte boundary
    assert_eq!((l4k.part_end_lba + 1) * 8, l512.part_end_lba + 1);
    assert_eq!(l4k.uefi_ntfs_start * 8, l512.uefi_ntfs_start);
    assert_eq!(l4k.persist_start * 8, l512.persist_start);
    assert_eq!(l4k.persist_len * 8, l512.persist_len);
}

#[test]
fn detect_image_kind_by_extension_and_magic() {
    let dir = std::env::temp_dir();
    let iso_path = dir.join(format!("rufus-test-{}.iso", std::process::id()));
    let img_path = dir.join(format!("rufus-test-{}.img", std::process::id()));
    let raw_path = dir.join(format!("rufus-test-raw-{}.img", std::process::id()));
    let mut iso_data = vec![0u8; 17 * 2048];
    iso_data[16 * 2048 + 1..16 * 2048 + 6].copy_from_slice(b"CD001");
    std::fs::write(&iso_path, &iso_data).unwrap();
    std::fs::write(&img_path, &iso_data).unwrap();
    std::fs::write(&raw_path, vec![0u8; 17 * 2048]).unwrap();
    assert_eq!(detect_image_kind(&iso_path), ImageKind::Iso);
    assert_eq!(detect_image_kind(&img_path), ImageKind::Iso); // magic peek
    assert_eq!(detect_image_kind(&raw_path), ImageKind::Raw); // no magic
    let _ = std::fs::remove_file(&iso_path);
    let _ = std::fs::remove_file(&img_path);
    let _ = std::fs::remove_file(&raw_path);
}

#[test]
fn detect_raw_compression_extensions() {
    assert_eq!(detect_raw_compression(Path::new("a.img")), RawCompression::None);
    assert_eq!(detect_raw_compression(Path::new("a.img.gz")), RawCompression::Gzip);
    assert_eq!(detect_raw_compression(Path::new("a.IMG.XZ")), RawCompression::Xz);
    assert_eq!(detect_raw_compression(Path::new("a.img.bz2")), RawCompression::Bzip2);
    assert_eq!(detect_raw_compression(Path::new("a.img.zst")), RawCompression::Zstd);
    assert_eq!(detect_raw_compression(Path::new("a.img.zstd")), RawCompression::Zstd);
    assert_eq!(detect_raw_compression(Path::new("a.zip")), RawCompression::Zip);
}

#[test]
fn zero_drive_writes_all_zeroes() {
    let dir = std::env::temp_dir().join(format!("rufus-zero-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("disk.img");
    let size = 64 * 1024u64;
    std::fs::write(&path, vec![0xAAu8; size as usize]).unwrap();
    let dev = Device {
        name: "disk.img".into(),
        path: path.to_string_lossy().to_string(),
        size,
        model: "test".into(),
        vendor: "test".into(),
        removable: true,
        serial: String::new(),
        sector_size: 512,
        bus: "test".into(),
        tran: String::new(),
    };
    let eng = Engine::new(Options {
        allow_system_disk: true,
        ..Default::default()
    });
    eng.zero_drive(&dev, &mut |_| {}).unwrap();
    let data = std::fs::read(&path).unwrap();
    assert_eq!(data.len(), size as usize);
    assert!(data.iter().all(|&b| b == 0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vhd_footer_and_save_image() {
    let size = 1024 * 1024u64;
    let footer = build_vhd_footer(size, [0x42; 16], 1_700_000_000);
    assert_eq!(&footer[0..8], b"conectix");
    assert_eq!(u32::from_be_bytes(footer[8..12].try_into().unwrap()), 2);
    assert_eq!(u64::from_be_bytes(footer[16..24].try_into().unwrap()), u64::MAX);
    assert_eq!(u64::from_be_bytes(footer[40..48].try_into().unwrap()), size);
    assert_eq!(u64::from_be_bytes(footer[48..56].try_into().unwrap()), size);
    assert_eq!(u32::from_be_bytes(footer[60..64].try_into().unwrap()), 2); // Fixed
    // Verify one's-complement checksum
    let stored = u32::from_be_bytes(footer[64..68].try_into().unwrap());
    let mut sum = 0u32;
    for (i, &b) in footer.iter().enumerate() {
        if !(64..68).contains(&i) {
            sum = sum.wrapping_add(b as u32);
        }
    }
    assert_eq!(stored, !sum);

    // Round-trip save_drive_to_image -> .vhd
    let dir = std::env::temp_dir().join(format!("rufus-vhd-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let src = dir.join("src.img");
    let dst = dir.join("out.vhd");
    let payload = vec![0x5Au8; 64 * 1024];
    std::fs::write(&src, &payload).unwrap();
    let dev = Device {
        name: "src.img".into(),
        path: src.to_string_lossy().to_string(),
        size: payload.len() as u64,
        model: "test".into(),
        vendor: "test".into(),
        removable: true,
        serial: String::new(),
        sector_size: 512,
        bus: "test".into(),
        tran: String::new(),
    };
    let eng = Engine::new(Options::default());
    eng.save_drive_to_image(&dev, &dst, false, &mut |_| {}).unwrap();
    let out = std::fs::read(&dst).unwrap();
    assert_eq!(out.len(), payload.len() + 512);
    assert_eq!(&out[payload.len()..payload.len() + 8], b"conectix");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn efi_boot_filename_detection() {
    let make_pe = |machine: u16| -> Vec<u8> {
        let mut buf = vec![0u8; 0x80];
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        buf[0x40..0x44].copy_from_slice(b"PE\0\0");
        buf[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
        buf
    };
    assert_eq!(efi_boot_filename(&make_pe(0x8664)), Some("BOOTX64.EFI"));
    assert_eq!(efi_boot_filename(&make_pe(0xAA64)), Some("BOOTAA64.EFI"));
    assert_eq!(efi_boot_filename(&make_pe(0x014C)), Some("BOOTIA32.EFI"));
    assert_eq!(efi_boot_filename(&make_pe(0x9999)), None);
    assert_eq!(efi_boot_filename(b"not-a-pe"), None);
}

#[test]
fn unattend_xml_flags() {
    let all = WueOptions {
        bypass_tpm: true,
        no_online_account: true,
        disable_data_collection: true,
        local_account: true,
        regional_same_as_user: true,
        offline_internal_drives: true,
        disable_bitlocker: true,
    };
    let xml = build_unattend_xml(&all, "testuser", "en-US", "Africa/Cairo");
    assert!(xml.starts_with("<?xml"));
    assert!(xml.contains("<HideOnlineAccountScreens>true</HideOnlineAccountScreens>"));
    assert!(xml.contains("<ProtectYourPC>3</ProtectYourPC>"));
    assert!(xml.contains("<Name>testuser</Name>"));
    assert!(xml.contains("<InputLocale>en-US</InputLocale>"));
    assert!(xml.contains("<TimeZone>Africa/Cairo</TimeZone>"));
    // offline internal disks (Rufus MSG_332): offlineServicing SanPolicy 4
    assert!(xml.contains("<settings pass=\"offlineServicing\">"));
    assert!(xml.contains("<SanPolicy>4</SanPolicy>"));
    // BitLocker automatic device encryption bypass
    assert!(xml.contains("<settings pass=\"specialize\">"));
    assert!(xml.contains("PreventDeviceEncryption"));
    // nothing enabled -> no OOBE flags, no account, no SanPolicy, no BitLocker
    let none = WueOptions {
        bypass_tpm: false,
        no_online_account: false,
        disable_data_collection: false,
        local_account: false,
        regional_same_as_user: false,
        offline_internal_drives: false,
        disable_bitlocker: false,
    };
    let xml = build_unattend_xml(&none, "user", "en-US", "UTC");
    assert!(!xml.contains("HideOnlineAccountScreens"));
    assert!(!xml.contains("UserAccounts"));
    assert!(!xml.contains("SanPolicy"));
    assert!(!xml.contains("PreventDeviceEncryption"));
}

#[test]
fn badblocks_tables_match_rufus() {
    // Rufus's "Number of passes" combobox: sel -> (passes, pattern set)
    assert_eq!(BadBlocksTest::from_sel(0).passes(), 1);
    assert_eq!(BadBlocksTest::from_sel(0).patterns(), &[&[0x55]]);
    assert_eq!(BadBlocksTest::from_sel(1).passes(), 2);
    assert_eq!(BadBlocksTest::from_sel(1).patterns(), &[&[0x55], &[0xaa]]);
    for sel in 2..=4 {
        assert_eq!(BadBlocksTest::from_sel(sel).passes(), 4);
    }
    assert_eq!(
        BadBlocksTest::from_sel(2).patterns(),
        &[&[0x00, 0xff, 0x55, 0xaa]]
    );
    assert_eq!(
        BadBlocksTest::from_sel(3).patterns(),
        &[&[0x00, 0xff, 0x33, 0xcc]]
    );
    assert_eq!(
        BadBlocksTest::from_sel(4).patterns(),
        &[&[0x00, 0xff, 0x1c71c7, 0xe38e38]]
    );
    assert_eq!(BB_PASSES_NAMES.len(), 5);
    assert_eq!(BB_PASSES_NAMES[0], "1 pass");
    assert_eq!(BB_PASSES_NAMES[4], "4 passes for TLC NAND");
}

#[test]
fn fill_pattern_repeats_pattern_bytes() {
    let mut b = vec![0u8; 1000];
    // single-byte patterns fill every byte
    fill_pattern(&mut b, 0x55);
    assert!(b.iter().all(|&x| x == 0x55));
    fill_pattern(&mut b, 0x00);
    assert!(b.iter().all(|&x| x == 0));
    fill_pattern(&mut b, 0xff);
    assert!(b.iter().all(|&x| x == 0xff));
    // multi-byte patterns repeat big-endian, like the original pattern_fill()
    fill_pattern(&mut b, 0x1c71c7);
    assert_eq!(&b[..6], &[0x1c, 0x71, 0xc7, 0x1c, 0x71, 0xc7]);
    fill_pattern(&mut b, 0xe38e38);
    assert_eq!(&b[..6], &[0xe3, 0x8e, 0x38, 0xe3, 0x8e, 0x38]);
    // random pattern just fills something
    fill_pattern(&mut b, u32::MAX);
}

#[test]
fn record_bad_block_is_sorted_and_unique() {
    let mut l = Vec::new();
    assert!(record_bad_block(&mut l, 5));
    assert!(record_bad_block(&mut l, 1));
    assert!(!record_bad_block(&mut l, 5));
    assert!(record_bad_block(&mut l, 3));
    assert_eq!(l, vec![1, 3, 5]);
}

// ---------- Windows To Go ----------

fn empty_iso(entries: Vec<iso9660::IsoEntry>) -> IsoImage {
    IsoImage {
        volume_id: "TEST".into(),
        logical_block_size: 2048,
        path_table_lba: 0,
        entries,
        boot_catalog_lba: None,
        boot_images: vec![],
    }
}

#[test]
fn find_windows_wim_is_case_insensitive() {
    let iso = empty_iso(vec![
        iso9660::IsoEntry {
            path: "boot/bcd".into(),
            is_dir: false,
            extent_lba: 0,
            size: 0,
            mtime: 0,
        },
        iso9660::IsoEntry {
            path: "SOURCES/INSTALL.WIM".into(),
            is_dir: false,
            extent_lba: 0,
            size: 10,
            mtime: 0,
        },
    ]);
    let w = find_windows_wim(&iso).expect("wim must be found");
    assert_eq!(w.path, "SOURCES/INSTALL.WIM");
    assert!(
        find_windows_wim(&empty_iso(vec![iso9660::IsoEntry {
            path: "sources/setup.exe".into(),
            is_dir: false,
            extent_lba: 0,
            size: 1,
            mtime: 0
        },]))
        .is_none(),
        "no install.wim → None"
    );
}

#[test]
fn parse_wim_xml_lists_editions() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?><WIM><IMAGE INDEX="2"><NAME>Windows 11 Pro</NAME><DESCRIPTION>d2</DESCRIPTION></IMAGE><IMAGE INDEX="1"><NAME>Windows 11 Home</NAME><DESCRIPTION>d1</DESCRIPTION></IMAGE></WIM>"#;
    let list = parse_wim_xml(xml);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].index, 1, "sorted by index");
    assert_eq!(list[0].name, "Windows 11 Home");
    assert_eq!(list[1].name, "Windows 11 Pro");
    // DISPLAYNAME wins over NAME (Rufus's fallback order)
    let l2 = parse_wim_xml(
        br#"<IMAGE INDEX="1"><NAME>N</NAME><DISPLAYNAME>Display N</DISPLAYNAME></IMAGE>"#,
    );
    assert_eq!(l2[0].name, "Display N");
    // UTF-16LE XML (some WIMs store the metadata that way)
    let mut u16xml = vec![0xFF, 0xFE];
    for c in "<IMAGE INDEX=\"3\"><NAME>X</NAME></IMAGE>".encode_utf16() {
        u16xml.extend_from_slice(&c.to_le_bytes());
    }
    let l3 = parse_wim_xml(&u16xml);
    assert_eq!(l3.len(), 1);
    assert_eq!(l3[0].index, 3);
    assert_eq!(l3[0].name, "X");
}

#[test]
fn ntfs_pbr_assembly_keeps_bpb_and_magic() {
    let mut bpb = [0xEEu8; 0x54 - 0x0B];
    bpb[0] = 0x00; // whatever mkfs wrote
    let br = assemble_ntfs_pbr(&bpb);
    // the ms-sys NTFS boot record spans the 8-sector $Boot area
    assert_eq!(br.len(), 0x54 + NTFS_BR_0X54.len());
    assert_eq!(br.len(), 4136);
    assert_eq!(
        &br[0x00..0x0B],
        &[0xEB, 0x52, 0x90, b'N', b'T', b'F', b'S', b' ', b' ', b' ', b' ']
    );
    assert_eq!(
        &br[0x0B..0x54],
        &bpb[..],
        "BPB written by mkfs.ntfs must be kept verbatim"
    );
    assert_eq!(&br[0x1FE..0x200], &[0x55, 0xAA], "boot signature");
}

#[test]
fn wim_image_list_rejects_non_wim() {
    // a zeroed file is not a WIM
    let dir = std::env::temp_dir().join(format!("rufus-wimhdr-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let p = dir.join("fake.iso");
    std::fs::write(&p, vec![0u8; 40 * 2048]).unwrap();
    assert!(wim_image_list(&p).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// In-memory media for badblocks tests; specific 512 KiB blocks can fail
/// on write, fail on read or silently return damaged content.
struct MockMedia {
    size: u64,
    stored: std::collections::BTreeMap<u64, Vec<u8>>,
    bad_write: Vec<u64>,
    bad_read: Vec<u64>,
    corrupt: Vec<u64>,
}

impl MockMedia {
    fn new(blocks: u64) -> Self {
        MockMedia {
            size: blocks * BB_BLOCK_SIZE,
            stored: Default::default(),
            bad_write: vec![],
            bad_read: vec![],
            corrupt: vec![],
        }
    }
}

impl BlockIo for MockMedia {
    fn size(&self) -> u64 {
        self.size
    }
    fn read_at(&mut self, off: u64, buf: &mut [u8]) -> Result<()> {
        let blk = off / BB_BLOCK_SIZE;
        let n = buf.len() as u64 / BB_BLOCK_SIZE;
        if (blk..blk + n).any(|b| self.bad_read.contains(&b)) {
            bail!("injected read fault");
        }
        for b in blk..blk + n {
            let s = ((b - blk) * BB_BLOCK_SIZE) as usize;
            let e = s + BB_BLOCK_SIZE as usize;
            match self.stored.get(&b) {
                Some(d) if !self.corrupt.contains(&b) => buf[s..e].copy_from_slice(d),
                _ => buf[s..e].fill(0xEE), // never written or damaged media
            }
        }
        Ok(())
    }
    fn write_at(&mut self, off: u64, buf: &[u8]) -> Result<()> {
        let blk = off / BB_BLOCK_SIZE;
        let n = buf.len() as u64 / BB_BLOCK_SIZE;
        if (blk..blk + n).any(|b| self.bad_write.contains(&b)) {
            bail!("injected write fault");
        }
        for b in blk..blk + n {
            let s = ((b - blk) * BB_BLOCK_SIZE) as usize;
            let mut d = buf[s..s + BB_BLOCK_SIZE as usize].to_vec();
            if self.corrupt.contains(&b) {
                d[..8].fill(0xEE); // media retains the pattern but damaged
            }
            self.stored.insert(b, d);
        }
        Ok(())
    }
}

#[test]
fn badblocks_healthy_media_passes_and_writes_pattern() {
    let mut io = MockMedia::new(8);
    let eng = Engine::new(Options {
        bb_test: BadBlocksTest::TwoPasses,
        ..Default::default()
    });
    let mut msgs = 0;
    eng.badblocks_test(&mut io, &mut |_| {
        msgs += 1;
    })
    .unwrap();
    assert!(msgs > 0);
    // the final pass's pattern (0xaa) must cover the whole device
    for b in 0..8 {
        assert!(
            io.stored[&b].iter().all(|&x| x == 0xaa),
            "block {b} not patterned"
        );
    }
}

#[test]
fn badblocks_reports_faulty_blocks() {
    let mut io = MockMedia::new(8);
    io.bad_write = vec![3];
    io.bad_read = vec![5];
    io.corrupt = vec![7];
    let eng = Engine::new(Options {
        bb_test: BadBlocksTest::OnePass,
        ..Default::default()
    });
    let err = eng.badblocks_test(&mut io, &mut |_| {}).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("3 bad block(s) found"), "{msg}");
    assert!(msg.contains("1 read, 1 write, 1 corruption"), "{msg}");
}

#[test]
fn badblocks_aborts_at_threshold() {
    // every block bad: the test must abort at BB_THRESHOLD like Rufus
    let blocks = (BB_THRESHOLD + 8) as u64;
    let mut io = MockMedia::new(blocks);
    io.bad_write = (0..blocks).collect();
    io.bad_read = (0..blocks).collect();
    let eng = Engine::new(Options {
        bb_test: BadBlocksTest::OnePass,
        ..Default::default()
    });
    let err = eng.badblocks_test(&mut io, &mut |_| {}).unwrap_err();
    assert!(format!("{err:#}").contains("Too many bad blocks"));
}
