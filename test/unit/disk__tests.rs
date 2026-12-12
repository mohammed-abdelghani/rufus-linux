use super::*;
use crate::gpt::{build_gpt_single, Guid};
use crate::mbr::{build_mbr, FsType, Partition};
use std::io::Cursor;

#[test]
fn inspect_table_mbr_gpt_empty() {
    // MBR image
    let mbr = build_mbr(
        &[Partition {
            bootable: true,
            fs: FsType::Fat32Lba,
            start_lba: 2048,
            sectors: 1000,
        }],
        None,
        7,
        255,
        63,
    );
    let mut cur = Cursor::new(mbr.to_vec());
    match inspect_table(&mut cur, SECTOR).unwrap() {
        TableInfo::Mbr(parts) => {
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].fs, FsType::Fat32Lba);
        }
        _ => panic!("expected MBR"),
    }
    // GPT image: protective MBR + header + entries at the right LBAs
    let disk_sectors = 16_777_216u64;
    let (mbr, hdr, entries) = build_gpt_single(
        disk_sectors,
        2048,
        disk_sectors - 2049,
        Guid([9u8; 16]),
        SECTOR,
    )
    .unwrap();
    let mut img = vec![0u8; disk_sectors as usize * 512];
    img[..512].copy_from_slice(&mbr);
    img[512..1024].copy_from_slice(&hdr);
    for (i, s) in entries.iter().enumerate() {
        let off = (2 + i) * 512;
        img[off..off + 512].copy_from_slice(s);
    }
    let mut cur = Cursor::new(img);
    match inspect_table(&mut cur, SECTOR).unwrap() {
        TableInfo::Gpt(parts) => {
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].first_lba, 2048);
            assert_eq!(parts[0].name, "Rufus Linux");
        }
        _ => panic!("expected GPT"),
    }
    // empty image
    let mut cur = Cursor::new(vec![0u8; 512]);
    assert!(matches!(
        inspect_table(&mut cur, SECTOR).unwrap(),
        TableInfo::Empty
    ));
}

/// A GPT written for a 4Kn device places the header at LBA 1 and the
/// entry array at LBA 2 in 4096-byte units; inspect_table must find it.
#[test]
fn inspect_table_gpt_4kn_offsets() {
    let sector_size = 4096u64;
    let disk_sectors = 16_777_216 / 8; // 8 GiB in 4Kn sectors
    let (mbr, hdr, entries) = build_gpt_single(
        disk_sectors,
        256,
        disk_sectors - 6,
        Guid([5u8; 16]),
        sector_size,
    )
    .unwrap();
    let mut img = vec![0u8; disk_sectors as usize * sector_size as usize];
    img[..512].copy_from_slice(&mbr);
    img[sector_size as usize..sector_size as usize + 512].copy_from_slice(&hdr);
    let flat: Vec<u8> = entries.iter().flatten().copied().collect();
    img[2 * sector_size as usize..2 * sector_size as usize + flat.len()].copy_from_slice(&flat);
    // backup header at the last LBA (not needed for inspection, but keep
    // the image honest)
    let last = (disk_sectors - 1) as usize * sector_size as usize;
    img[last..last + 512].copy_from_slice(&hdr);

    let mut cur = Cursor::new(img);
    match inspect_table(&mut cur, sector_size).unwrap() {
        TableInfo::Gpt(parts) => {
            assert_eq!(parts.len(), 1);
            assert_eq!(parts[0].first_lba, 256);
            assert_eq!(parts[0].last_lba, disk_sectors - 6);
            assert_eq!(parts[0].name, "Rufus Linux");
        }
        _ => panic!("expected GPT"),
    }
    // the same bytes misread as 512-byte sectors must NOT parse as GPT
    // (the header sits at byte 4096, not 512 — parse fails)
    let mut cur = Cursor::new(cur.into_inner());
    assert!(inspect_table(&mut cur, SECTOR).is_err());
}

/// The HDIO_GETGEO buffer must mirror the kernel's `struct hd_geometry`
/// exactly (linux/hdreg.h): heads, sectors, cylinders, then
/// `unsigned long start`. The expected sizes/offsets below follow from
/// the kernel header's field types, not from this program's output:
/// on LP64 `start` is 8 bytes, so the struct is 16 bytes with `start`
/// at offset 8; on 32-bit targets it is 8 bytes with `start` at
/// offset 4.
#[test]
fn hd_geometry_layout_matches_kernel_struct() {
    assert_eq!(
        std::mem::size_of::<libc::c_ulong>(),
        std::mem::size_of::<usize>()
    );
    if cfg!(target_pointer_width = "64") {
        assert_eq!(std::mem::size_of::<HdGeometry>(), 16);
        assert_eq!(std::mem::offset_of!(HdGeometry, start), 8);
    } else if cfg!(target_pointer_width = "32") {
        assert_eq!(std::mem::size_of::<HdGeometry>(), 8);
        assert_eq!(std::mem::offset_of!(HdGeometry, start), 4);
    }
}
