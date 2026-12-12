use super::*;

#[test]
fn build_parse_roundtrip() {
    let parts = vec![
        Partition {
            bootable: true,
            fs: FsType::Fat32Lba,
            start_lba: 2048,
            sectors: 1_000_000,
        },
        Partition {
            bootable: false,
            fs: FsType::Linux,
            start_lba: 1_002_048,
            sectors: 524_288,
        },
    ];
    let sec = build_mbr(&parts, None, 0xDEAD_BEEF, 255, 63);
    assert!(valid_signature(&sec));
    let (parsed, sig, disk_sig) = parse_mbr(&sec);
    assert_eq!(parsed.len(), 2);
    assert!(parsed[0].bootable);
    assert_eq!(parsed[0].fs, FsType::Fat32Lba);
    assert_eq!(parsed[0].start_lba, 2048);
    assert_eq!(parsed[0].sectors, 1_000_000);
    assert!(!parsed[1].bootable);
    assert_eq!(parsed[1].fs, FsType::Linux);
    assert_eq!(parsed[1].start_lba, 1_002_048);
    assert_eq!(parsed[1].sectors, 524_288);
    assert_eq!(sig, 0xAA55); // boot signature
                             // disk signature: parse_mbr returns the low 16 bits at 0x1B8
    assert_eq!(disk_sig, 0xBEEF);
}

#[test]
fn rufus_extra_partition_type_roundtrip() {
    // the old-BIOS-fixes "BIOS Compatibility" partition (type 0xEA)
    let sec = build_mbr(
        &[Partition {
            bootable: false,
            fs: FsType::RufusExtra,
            start_lba: 130_977,
            sectors: 63,
        }],
        None,
        1,
        255,
        63,
    );
    let (parts, _, _) = parse_mbr(&sec);
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].fs, FsType::RufusExtra);
    assert_eq!(parts[0].fs as u8, 0xEA);
    assert!(!parts[0].bootable);
    // must not be mistaken for a GPT protective entry
    assert!(matches!(detect_style(&sec), PartitionStyle::Mbr(_)));
}

#[test]
fn boot_code_and_signature_placement() {
    let code = vec![0x90u8; 440];
    let sec = build_mbr(
        &[Partition {
            bootable: true,
            fs: FsType::Fat32Lba,
            start_lba: 2048,
            sectors: 100,
        }],
        Some(&code),
        0x1122_3344,
        255,
        63,
    );
    assert!(sec[..440].iter().all(|&b| b == 0x90));
    assert_eq!(
        u32::from_le_bytes(sec[0x1B8..0x1BC].try_into().unwrap()),
        0x1122_3344
    );
}

#[test]
fn chs_fields_standard_geometry() {
    // lba 2048 with 255 heads / 63 spt -> cyl 0, head 32, sector 33
    let (h, s, c) = chs_fields(2048, 100, 255, 63);
    assert_eq!(h, 32);
    assert_eq!(s & 0x3F, 32);
    assert_eq!(c, 0);
}

#[test]
fn detect_style_cases() {
    let empty = [0u8; 512];
    assert!(matches!(detect_style(&empty), PartitionStyle::Empty));
    let mut gpt = [0u8; 512];
    gpt[510] = 0x55;
    gpt[511] = 0xAA;
    gpt[0x1C2] = 0xEE;
    gpt[0x1CA..0x1CE].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    assert!(matches!(detect_style(&gpt), PartitionStyle::Gpt));
    let mbr = build_mbr(
        &[Partition {
            bootable: true,
            fs: FsType::Fat32Lba,
            start_lba: 2048,
            sectors: 1000,
        }],
        None,
        1,
        255,
        63,
    );
    assert!(matches!(detect_style(&mbr), PartitionStyle::Mbr(_)));
}
