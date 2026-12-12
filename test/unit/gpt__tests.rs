use super::*;

#[test]
fn crc32_known_vectors() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn guid_strings_mixed_endian() {
    assert_eq!(
        Guid::EFI_SYSTEM.to_string(),
        "C12A7328-F81F-11D2-BA4B-00A0C93EC93B"
    );
    assert_eq!(
        Guid::MS_BASIC_DATA.to_string(),
        "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7"
    );
    assert_eq!(
        Guid::LINUX_FS.to_string(),
        "0FC63DAF-8483-4772-8E79-3D69D8477DE4"
    );
}

#[test]
fn build_gpt_single_layout_and_roundtrip() {
    let disk_sectors = 16_777_216u64; // 8 GiB
    let part_end = disk_sectors - 2049;
    let (mbr, hdr, entries) =
        build_gpt_single(disk_sectors, 2048, part_end, Guid([7u8; 16]), 512).unwrap();
    // protective MBR
    assert_eq!(mbr[0x1C2], 0xEE);
    assert_eq!(mbr[510], 0x55);
    assert_eq!(mbr[511], 0xAA);
    // header fields
    assert_eq!(&hdr[0..8], GPT_SIGNATURE);
    assert_eq!(u64::from_le_bytes(hdr[72..80].try_into().unwrap()), 2); // entries LBA
    assert_eq!(u32::from_le_bytes(hdr[80..84].try_into().unwrap()), 128);
    assert_eq!(u32::from_le_bytes(hdr[84..88].try_into().unwrap()), 128);
    assert_eq!(u64::from_le_bytes(hdr[40..48].try_into().unwrap()), 34);
    assert_eq!(
        u64::from_le_bytes(hdr[48..56].try_into().unwrap()),
        disk_sectors - 34
    );
    // header CRC self-consistent
    let mut h = hdr;
    h[16..20].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        u32::from_le_bytes(hdr[16..20].try_into().unwrap()),
        crc32(&h[..92])
    );
    // entries CRC matches
    let mut eb = Vec::with_capacity(entries.len() * 512);
    for s in &entries {
        eb.extend_from_slice(s);
    }
    assert_eq!(
        u64::from_le_bytes(hdr[88..96].try_into().unwrap()),
        crc32(&eb) as u64
    );
    // round-trip: parse back the built table
    let parts = parse_gpt(&hdr, &entries).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].type_guid, Guid::MS_BASIC_DATA);
    assert_eq!(parts[0].first_lba, 2048);
    assert_eq!(parts[0].last_lba, part_end);
    assert_eq!(parts[0].name, "Rufus Linux");
}

#[test]
fn build_gpt_rejects_bad_range() {
    // end LBA must be strictly below the disk size
    assert!(build_gpt_single(100_000, 2048, 100_000, Guid([1u8; 16]), 512).is_err());
    assert!(build_gpt_single(100_000, 2048, 2048, Guid([1u8; 16]), 512).is_err());
    // empty range
}

#[test]
fn build_gpt_4kn_layout() {
    // 4Kn device: LBAs are 4096-byte units, the entry array occupies
    // 4 sectors instead of 32, so the usable range starts at LBA 6
    let disk_sectors = 2_097_152u64; // 8 GiB
    let part_end = disk_sectors - 6;
    let (_mbr, hdr, _entries) =
        build_gpt_single(disk_sectors, 256, part_end, Guid([3u8; 16]), 4096).unwrap();
    assert_eq!(&hdr[0..8], GPT_SIGNATURE);
    assert_eq!(u64::from_le_bytes(hdr[40..48].try_into().unwrap()), 6); // first usable
    assert_eq!(
        u64::from_le_bytes(hdr[48..56].try_into().unwrap()),
        disk_sectors - 6 // last usable = last - entry_sectors - 1
    );
    assert_eq!(gpt_entry_sectors(512), 32);
    assert_eq!(gpt_entry_sectors(4096), 4);
}
