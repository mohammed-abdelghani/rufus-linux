use super::*;
use std::io::Cursor;

const GIB: u64 = 1024 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

#[test]
fn params_64mib_geometry() {
    let p = compute_params(64 * MIB, 512).unwrap();
    assert_eq!(p.bytes_per_sector, 512);
    assert_eq!(p.sectors_per_cluster, 1); // 64 MiB is within the smallest tier
    assert_eq!(p.reserved_sectors, 32);
    assert_eq!(p.num_fats, 2);
    assert_eq!(p.root_cluster, 2);
    assert_eq!(p.total_sectors, 64 * MIB / 512);
    assert_eq!(
        compute_params(1024 * MIB, 512).unwrap().sectors_per_cluster,
        8
    );
}

#[test]
fn params_cluster_size_tiers() {
    assert_eq!(
        compute_params(260 * MIB, 512).unwrap().sectors_per_cluster,
        1
    );
    assert_eq!(compute_params(8 * GIB, 512).unwrap().sectors_per_cluster, 8);
    assert_eq!(
        compute_params(16 * GIB, 512).unwrap().sectors_per_cluster,
        16
    );
    assert_eq!(
        compute_params(32 * GIB, 512).unwrap().sectors_per_cluster,
        32
    );
    assert_eq!(
        compute_params(64 * GIB, 512).unwrap().sectors_per_cluster,
        64
    );
    assert_eq!(
        compute_params(128 * GIB, 512).unwrap().sectors_per_cluster,
        128
    );
}

#[test]
fn params_too_small_or_too_large() {
    assert!(compute_params(MIB, 512).is_err());
    // >2 TiB cannot be expressed in the 32-bit total-sectors field
    assert!(compute_params(3 * 1024 * GIB, 512).is_err());
}

#[test]
fn manual_cluster_size_override() {
    let p = compute_params_with_cluster(512 * MIB, 512, Some(4096)).unwrap();
    assert_eq!(p.sectors_per_cluster, 8);
    let p2 = compute_params_with_cluster(1024 * MIB, 512, Some(8192)).unwrap();
    assert_eq!(p2.sectors_per_cluster, 16);
    // invalid: not power of two, smaller than sector, or > 128 sectors
    assert!(compute_params_with_cluster(512 * MIB, 512, Some(3000)).is_err());
    assert!(compute_params_with_cluster(512 * MIB, 512, Some(256)).is_err());
    assert!(compute_params_with_cluster(512 * MIB, 512, Some(128 * 1024)).is_err());
}

#[test]
fn format_produces_valid_on_disk_structures() {
    let bytes = 64 * MIB;
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    let p = format_fat32(&mut buf, bytes, 512, "test", 2048, false, &mut |_, _| {}).unwrap();
    let v = buf.into_inner();
    // boot sector
    assert_eq!(&v[0..3], &[0xEB, 0x58, 0x90]);
    assert_eq!(u16::from_le_bytes([v[11], v[12]]), 512);
    assert_eq!(v[13] as u32, p.sectors_per_cluster);
    assert_eq!(u16::from_le_bytes([v[14], v[15]]), 32); // reserved
    assert_eq!(v[16], 2); // FATs
    assert_eq!(
        u32::from_le_bytes(v[36..40].try_into().unwrap()),
        p.sectors_per_fat
    );
    assert_eq!(u32::from_le_bytes(v[28..32].try_into().unwrap()), 2048); // hidden
    assert_eq!(&v[82..90], b"FAT32   ");
    assert_eq!(&v[510..512], &[0x55, 0xAA]);
    // FSInfo in reserved sector 1 (trail sig in the LAST two bytes per spec)
    assert_eq!(&v[512..516], b"RRaA");
    assert_eq!(&v[512 + 484..512 + 488], b"rrAa");
    assert_eq!(&v[512 + 510..512 + 512], &[0x55, 0xAA]);
    assert_eq!(&v[512 + 496..512 + 508], &[0u8; 12]); // reserved2 untouched
                                                      // backup boot sector (sector 6) mirrors the primary
    assert_eq!(&v[0..512], &v[6 * 512..7 * 512]);
    // backup FSInfo (sector 7) mirrors the primary
    assert_eq!(&v[512..1024], &v[7 * 512..8 * 512]);
    // FAT1 at sector 32: media, cluster1=EOF, cluster2(root)=EOC
    let fat_off = 32 * 512;
    assert_eq!(&v[fat_off..fat_off + 4], &[0xF8, 0xFF, 0xFF, 0x0F]);
    assert_eq!(
        u32::from_le_bytes(v[fat_off + 4..fat_off + 8].try_into().unwrap()),
        0xFFFF_FFFF
    );
    assert_eq!(
        u32::from_le_bytes(v[fat_off + 8..fat_off + 12].try_into().unwrap()),
        0x0FFF_FFFF
    );
    // FAT2 mirrors FAT1
    let fat2_off = (32 + p.sectors_per_fat as usize) * 512;
    assert_eq!(&v[fat_off..fat_off + 12], &v[fat2_off..fat2_off + 12]);
    // root directory cluster: volume label entry first, rest zeroed
    let root_off = p.data_start as usize * 512;
    let root_len = p.sectors_per_cluster as usize * 512;
    assert_eq!(v[root_off + 11], 0x08); // ATTR_VOLUME_ID
    assert_eq!(&v[root_off..root_off + 11], b"TEST       ");
    assert!(v[root_off + 32..root_off + root_len]
        .iter()
        .all(|&b| b == 0));
}

#[test]
fn label_uppercased_and_space_padded() {
    let bytes = 64 * MIB;
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    format_fat32(&mut buf, bytes, 512, "my usb", 0, false, &mut |_, _| {}).unwrap();
    let v = buf.into_inner();
    assert_eq!(&v[71..82], b"MY USB     ");
}

#[test]
fn empty_label_writes_no_root_entry() {
    let bytes = 64 * MIB;
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    let p = format_fat32(&mut buf, bytes, 512, "", 0, false, &mut |_, _| {}).unwrap();
    let v = buf.into_inner();
    let root_off = p.data_start as usize * 512;
    assert!(v[root_off..root_off + 32].iter().all(|&b| b == 0));
    // boot sector label field stays space-padded blanks
    assert_eq!(&v[71..82], &[b' '; 11]);
}

#[test]
fn quick_format_progress_fills_0_to_100() {
    // a quick format writes only reserved + FATs + root: the callback
    // total covers exactly those bytes and ends at 100%, so a progress
    // bar actually moves instead of sitting at ~0% (partition-relative
    // percentages stay near zero for real drive sizes)
    let bytes = 64 * MIB;
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    let mut calls: Vec<(u64, u64)> = Vec::new();
    format_fat32(&mut buf, bytes, 512, "", 0, false, &mut |d, t| {
        calls.push((d, t))
    })
    .unwrap();
    let (last_done, total) = *calls.last().unwrap();
    assert_eq!(last_done, total, "quick format must end at 100%");
    assert!(calls.iter().all(|&(_, t)| t == total), "total is constant");
    assert!(calls.windows(2).all(|w| w[0].0 <= w[1].0), "monotonic");
    // metadata only — nowhere near the 64 MiB partition size
    assert!(
        total < bytes / 2,
        "total {total} must be the written metadata"
    );
    assert!(calls.len() >= 3, "one callback per format step");
}

#[test]
fn full_format_progress_fills_0_to_100() {
    // non-quick format adds the data-area zeroing to the same total
    let bytes = 64 * MIB;
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    let mut last = (0u64, 0u64);
    format_fat32(&mut buf, bytes, 512, "", 0, true, &mut |d, t| last = (d, t)).unwrap();
    assert_eq!(last.0, last.1, "full format must end at 100%");
    assert!(last.1 > bytes / 2, "zeroing dominates the total");
}

#[test]
fn params_4kn_shrinks_cluster_to_meet_minimum() {
    // on 4096-byte sectors the byte-based tier alone gives too few clusters
    let p = compute_params(512 * MIB, 4096).unwrap();
    assert_eq!(p.bytes_per_sector, 4096);
    assert_eq!(p.sectors_per_cluster, 1); // shrunk from tier 8
    assert!(p.total_clusters >= 65525);
    // too small even with 1-sector clusters
    assert!(compute_params(64 * MIB, 4096).is_err());
}

#[test]
fn format_4kn_layout() {
    let bytes = 280 * MIB; // smallest practical 4Kn FAT32
    let mut buf = Cursor::new(vec![0u8; bytes as usize]);
    let p = format_fat32(&mut buf, bytes, 4096, "4KN", 256, false, &mut |_, _| {}).unwrap();
    assert_eq!(p.bytes_per_sector, 4096);
    let v = buf.into_inner();
    // boot sector signature in the LAST two bytes of the 4096-byte sector
    assert_eq!(&v[4094..4096], &[0x55, 0xAA]);
    assert_eq!(v[11..13], [0x00, 0x10]); // BPB bytes-per-sector = 4096 LE
    assert_eq!(u32::from_le_bytes(v[28..32].try_into().unwrap()), 256); // hidden
                                                                        // FSInfo sits in reserved sector 1 (bytes 4096..8192), trail sig @510
    assert_eq!(&v[4096..4100], b"RRaA");
    assert_eq!(&v[4096 + 484..4096 + 488], b"rrAa");
    assert_eq!(&v[4096 + 510..4096 + 512], &[0x55, 0xAA]);
    // backup boot sector at sector 6 mirrors the primary
    assert_eq!(&v[0..4096], &v[6 * 4096..7 * 4096]);
    // FAT1 at reserved sector 32
    let fat_off = 32 * 4096;
    assert_eq!(&v[fat_off..fat_off + 4], &[0xF8, 0xFF, 0xFF, 0x0F]);
}

// ----- reader tests ---------------------------------------------------

/// A formatted volume with helpers to grow directories and files.
struct Vol {
    p: Fat32Params,
    buf: Vec<u8>,
}

impl Vol {
    fn new() -> Self {
        let bytes = 64 * MIB;
        let mut buf = vec![0u8; bytes as usize];
        let p = format_fat32(
            &mut Cursor::new(&mut buf[..]),
            bytes,
            512,
            "V",
            0,
            false,
            &mut |_, _| {},
        )
        .unwrap();
        Vol { p, buf }
    }
    fn fat(&self, c: u32) -> u32 {
        let off = 32 * 512 + c as usize * 4;
        u32::from_le_bytes(self.buf[off..off + 4].try_into().unwrap()) & 0x0FFF_FFFF
    }
    fn set_fat(&mut self, c: u32, v: u32) {
        let off = 32 * 512 + c as usize * 4;
        self.buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }
    /// Allocate `n` contiguous free clusters linked into a chain.
    fn alloc(&mut self, n: u32) -> u32 {
        let mut start = None;
        let mut count = 0u32;
        let mut last = 0u32;
        for c in 3..u32::MAX {
            if self.fat(c) != 0 {
                continue;
            }
            if start.is_none() {
                start = Some(c);
            } else {
                self.set_fat(last, c);
            }
            last = c;
            count += 1;
            if count == n {
                break;
            }
        }
        self.set_fat(last, 0x0FFF_FFFF); // EOC
        start.unwrap()
    }
    fn entry_off(&self, dir_cluster: u32, slot: usize) -> usize {
        self.p.data_start as usize * 512
            + (dir_cluster as usize - 2) * self.p.sectors_per_cluster as usize * 512
            + slot * 32
    }
    fn put_entry(&mut self, dir_cluster: u32, slot: usize, e: &[u8; 32]) {
        let off = self.entry_off(dir_cluster, slot);
        self.buf[off..off + 32].copy_from_slice(e);
    }
    fn short_entry(short: &[u8; 11], attr: u8, first: u32, size: u64) -> [u8; 32] {
        let mut e = [0u8; 32];
        e[0..11].copy_from_slice(short);
        e[11] = attr;
        e[20..22].copy_from_slice(&((first >> 16) as u16).to_le_bytes());
        e[26..28].copy_from_slice(&((first & 0xFFFF) as u16).to_le_bytes());
        e[28..32].copy_from_slice(&(size as u32).to_le_bytes());
        e
    }
    /// One LFN part (on-disk order: highest seq with 0x40 first).
    fn lfn_entry(seq: u8, units: &[u16], sum: u8) -> [u8; 32] {
        let mut e = [0u8; 32];
        e[0] = seq;
        e[11] = ATTR_LONG_NAME;
        e[12] = 0;
        e[13] = sum;
        let mut raw = [0u8; 26];
        for (i, u) in units.iter().take(13).enumerate() {
            raw[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        e[1..11].copy_from_slice(&raw[0..10]);
        e[14..26].copy_from_slice(&raw[10..22]);
        e[28..32].copy_from_slice(&raw[22..26]);
        e
    }
}

fn lfn_units(name: &str) -> Vec<Vec<u16>> {
    let mut units: Vec<u16> = name.encode_utf16().collect();
    units.push(0x0000);
    while !units.len().is_multiple_of(13) {
        units.push(0xFFFF);
    }
    units.chunks(13).map(|c| c.to_vec()).collect()
}

#[test]
fn reader_finds_83_file_and_chain() {
    let mut vol = Vol::new();
    let first = vol.alloc(3);
    vol.put_entry(
        vol.p.root_cluster,
        1, // slot 0 is the volume label entry
        &Vol::short_entry(b"LDLINUX SYS", 0x20, first, 1500),
    );
    let mut cur = Cursor::new(&mut vol.buf[..]);
    let v = FatVolume::open(&mut cur).unwrap();
    let e = v.find(&mut cur, "ldlinux.sys").unwrap().unwrap();
    assert_eq!(e.first_cluster, first);
    assert_eq!(e.size, 1500);
    let lbas = v.file_lbas(&mut cur, e.first_cluster, e.size).unwrap();
    assert_eq!(lbas.len(), 3); // 1500 bytes -> 3 sectors
    assert_eq!(lbas[0], v.cluster_offset(first) / 512);
    assert_eq!(lbas[1], lbas[0] + 1);
    assert_eq!(lbas[2], lbas[0] + 2);
    assert!(v.find(&mut cur, "missing.sys").unwrap().is_none());
}

#[test]
fn reader_walks_lfn_subdirs() {
    let mut vol = Vol::new();
    // /boot (short name)
    let boot_c = vol.alloc(1);
    vol.put_entry(
        vol.p.root_cluster,
        1,
        &Vol::short_entry(b"BOOT       ", ATTR_DIRECTORY, boot_c, 0),
    );
    // /boot/i386-pc — LFN over an alias short name
    let i386_c = vol.alloc(1);
    let alias = b"I386~1     ";
    let sum = lfn_checksum(alias);
    let units = lfn_units("i386-pc");
    vol.put_entry(
        boot_c,
        0,
        &Vol::lfn_entry(0x40 | units.len() as u8, &units[0], sum),
    );
    vol.put_entry(
        boot_c,
        1,
        &Vol::short_entry(alias, ATTR_DIRECTORY, i386_c, 0),
    );
    // /boot/i386-pc/core.img — 8.3 short name, contiguous chain of 86
    // clusters (44_000 bytes at 1 sector/cluster)
    let core_c = vol.alloc(86);
    vol.put_entry(
        i386_c,
        0,
        &Vol::short_entry(b"CORE    IMG", 0x20, core_c, 44_000),
    );
    let mut cur = Cursor::new(&mut vol.buf[..]);
    let v = FatVolume::open(&mut cur).unwrap();
    let e = v
        .find(&mut cur, "boot/i386-pc/core.img")
        .unwrap()
        .expect("core.img must be found through the LFN subdir");
    assert_eq!(e.first_cluster, core_c);
    let lbas = v.file_lbas(&mut cur, core_c, 44_000).unwrap();
    assert_eq!(lbas.len(), 44_000u64.div_ceil(512) as usize);
    assert!(lbas.windows(2).all(|w| w[1] == w[0] + 1));
    // case-insensitive 8.3 lookup
    assert!(v.find(&mut cur, "BOOT/I386-PC/core.img").unwrap().is_some());
}

#[test]
fn reader_rejects_looping_chain() {
    let mut vol = Vol::new();
    let first = vol.alloc(3);
    // point the last cluster back at the first: loop
    vol.set_fat(first + 2, first);
    vol.put_entry(
        vol.p.root_cluster,
        1,
        &Vol::short_entry(b"LOOP    SYS", 0x20, first, 10_000),
    );
    let mut cur = Cursor::new(&mut vol.buf[..]);
    let v = FatVolume::open(&mut cur).unwrap();
    assert!(matches!(
        v.chain(&mut cur, first),
        Err(Error::BadFat32("cluster chain loop"))
    ));
    // find() only walks directories; the loop bites when the file's
    // cluster chain is followed
    let e = v.find(&mut cur, "loop.sys").unwrap().unwrap();
    assert!(v.file_lbas(&mut cur, e.first_cluster, e.size).is_err());
}

/// First data sector derived directly from the boot sector BPB
/// (Microsoft FAT spec): reserved sectors + both FATs. FAT32 keeps the
/// root directory in the data region, so nothing else precedes it.
fn bpb_data_start(buf: &[u8]) -> u32 {
    let reserved = u16::from_le_bytes([buf[14], buf[15]]);
    let nfats = buf[16] as u32;
    let fat_size = u32::from_le_bytes(buf[36..40].try_into().unwrap());
    reserved as u32 + nfats * fat_size
}

/// cluster_offset() and file_lbas() must agree with a layout computed
/// independently from the on-disk BPB, not from program state.
#[test]
fn cluster_offset_and_file_lbas_match_bpb_derived_layout() {
    let mut vol = Vol::new();
    let data_start = bpb_data_start(&vol.buf[..512]);
    let first = vol.alloc(2); // 2 clusters; the 64 MiB volume has 1 sector/cluster
                              // Marker bytes at the spec-derived byte offsets of the chain.
    let off1 = (data_start as usize + (first as usize - 2)) * 512;
    vol.buf[off1] = 0xAA;
    vol.buf[off1 + 512] = 0xBB;
    let lbas = {
        let mut cur = Cursor::new(&mut vol.buf[..]);
        let v = FatVolume::open(&mut cur).unwrap();
        // Cluster 2 is the first data cluster (FAT32 spec).
        assert_eq!(v.cluster_offset(2), data_start as u64 * 512);
        assert_eq!(v.cluster_offset(first), off1 as u64);
        // A 1024-byte file fills both sectors of the 2-cluster chain.
        v.file_lbas(&mut cur, first, 1024).unwrap()
    };
    assert_eq!(
        lbas,
        vec![
            (data_start + first - 2) as u64,
            (data_start + first - 1) as u64
        ]
    );
    for (lba, mark) in lbas.iter().zip([0xAAu8, 0xBBu8]) {
        assert_eq!(vol.buf[*lba as usize * 512], mark);
    }
}

/// read_dir() must skip the volume-label and deleted entries, decode
/// 8.3 names and join LFN parts, and report cluster/size from the
/// directory entries.
#[test]
fn read_dir_skips_label_and_deleted_and_joins_lfn() {
    let mut vol = Vol::new();
    // slot 0: volume label written by format_fat32 ("V") — must be skipped
    let f1 = vol.alloc(1);
    vol.put_entry(
        vol.p.root_cluster,
        1,
        &Vol::short_entry(b"AFILE   TXT", 0x20, f1, 33),
    );
    // slot 2: deleted entry (0xE5) — must be skipped
    let mut del = Vol::short_entry(b"OLD     DAT", 0x20, 4, 1);
    del[0] = 0xE5;
    vol.put_entry(vol.p.root_cluster, 2, &del);
    // slots 3/4: LFN "readme.txt" over a short alias
    let f2 = vol.alloc(1);
    let alias = b"README~1TXT";
    let sum = lfn_checksum(alias);
    let units = lfn_units("readme.txt");
    assert_eq!(units.len(), 1); // 10 chars + NUL fit in one LFN unit
    vol.put_entry(
        vol.p.root_cluster,
        3,
        &Vol::lfn_entry(0x40 | units.len() as u8, &units[0], sum),
    );
    vol.put_entry(vol.p.root_cluster, 4, &Vol::short_entry(alias, 0x20, f2, 7));
    let mut cur = Cursor::new(&mut vol.buf[..]);
    let v = FatVolume::open(&mut cur).unwrap();
    let entries = v.read_dir(&mut cur, v.root_cluster).unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, vec!["AFILE.TXT", "readme.txt"]);
    assert_eq!(entries[0].first_cluster, f1);
    assert_eq!(entries[0].size, 33);
    assert_eq!(entries[1].first_cluster, f2);
    assert_eq!(entries[1].size, 7);
    assert!(entries.iter().all(|e| !e.is_dir));
}
