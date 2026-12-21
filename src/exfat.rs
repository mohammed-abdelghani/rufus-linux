//! Minimal spec-compliant native exFAT formatter (Microsoft exFAT 1.00).
//!
//! Creates a valid exFAT volume with Main + Backup Boot Regions, exact
//! BootChecksum, FAT table, Allocation Bitmap, compressed Up-case Table,
//! and Root Directory containing Bitmap, Up-case, and Volume Label entries.

use crate::error::{Error, Result};
use std::io::{Seek, SeekFrom, Write};

const BOOT_REGION_SECTORS: u32 = 12;
const FAT_OFFSET_SECTORS: u32 = 24;
const BITMAP_CLUSTER: u32 = 2;
const UPCASE_CLUSTER: u32 = 3;
const ROOT_CLUSTER: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExfatParams {
    pub bytes_per_sector: u32,
    pub bytes_per_sector_shift: u8,
    pub sectors_per_cluster: u32,
    pub sectors_per_cluster_shift: u8,
    pub volume_length_sectors: u64,
    pub fat_offset_sectors: u32,
    pub fat_length_sectors: u32,
    pub cluster_heap_offset_sectors: u32,
    pub cluster_count: u32,
}

/// Compute exFAT geometry for a partition of `partition_bytes`.
pub fn compute_params(
    partition_bytes: u64,
    bps: u32,
    cluster_bytes: Option<u32>,
) -> Result<ExfatParams> {
    if !matches!(bps, 512 | 4096) {
        return Err(Error::BadFat32("exFAT sector size must be 512 or 4096"));
    }
    let bps_shift = bps.trailing_zeros() as u8;
    let total_sectors = partition_bytes / bps as u64;
    if total_sectors < 256 {
        return Err(Error::PartitionTooSmall);
    }
    let spc = if let Some(cb) = cluster_bytes {
        if cb == 0 || !cb.is_power_of_two() || cb < bps {
            return Err(Error::BadFat32("cluster size must be a power of two >= sector size"));
        }
        cb / bps
    } else if partition_bytes <= 256 * 1024 * 1024 {
        (4096u32 / bps).max(1)
    } else if partition_bytes <= 32 * 1024 * 1024 * 1024u64 {
        (32 * 1024u32 / bps).max(1)
    } else {
        (128 * 1024u32 / bps).max(1)
    };
    let spc_shift = spc.trailing_zeros() as u8;
    if bps_shift + spc_shift > 25 {
        return Err(Error::BadFat32("exFAT cluster size exceeds 32 MiB"));
    }

    // Reserve FAT sized generously for the maximum possible cluster count.
    let approx_clusters = total_sectors.saturating_sub(FAT_OFFSET_SECTORS as u64) / spc as u64;
    let fat_bytes = (approx_clusters + 2) * 4;
    let fat_length = fat_bytes.div_ceil(bps as u64) as u32;
    let heap_offset = FAT_OFFSET_SECTORS + fat_length;
    // Align ClusterHeapOffset to cluster boundary for cleaner flash performance
    let align = spc;
    let heap_offset = heap_offset.div_ceil(align) * align;
    let usable_sectors = total_sectors.saturating_sub(heap_offset as u64);
    let cluster_count = (usable_sectors / spc as u64) as u32;
    if cluster_count < 8 {
        return Err(Error::PartitionTooSmall);
    }
    Ok(ExfatParams {
        bytes_per_sector: bps,
        bytes_per_sector_shift: bps_shift,
        sectors_per_cluster: spc,
        sectors_per_cluster_shift: spc_shift,
        volume_length_sectors: total_sectors,
        fat_offset_sectors: FAT_OFFSET_SECTORS,
        fat_length_sectors: fat_length,
        cluster_heap_offset_sectors: heap_offset,
        cluster_count,
    })
}

/// Compute the Microsoft exFAT §3.1.2 rotating-right BootChecksum over
/// sectors 0..=10, skipping VolumeFlags (106..=107) and PercentInUse (112).
pub fn boot_checksum(sectors_0_to_10: &[u8]) -> u32 {
    let mut sum = 0u32;
    for (idx, &b) in sectors_0_to_10.iter().enumerate() {
        if idx == 106 || idx == 107 || idx == 112 {
            continue;
        }
        sum = sum.rotate_right(1).wrapping_add(b as u32);
    }
    sum
}

/// Build the compressed exFAT Up-case Table (ASCII a-z mapped to A-Z, remaining
/// code points identity-mapped) and return `(bytes, checksum)`.
pub fn build_upcase_table() -> (Vec<u8>, u32) {
    let mut out = Vec::with_capacity(256);
    for cp in 0u16..=127 {
        let up = if (b'a' as u16..=b'z' as u16).contains(&cp) {
            cp - 32
        } else {
            cp
        };
        out.extend_from_slice(&up.to_le_bytes());
    }
    // Compress remaining range 128..=65535 using exFAT run-compression marker 0xFFFF
    let remaining = 65536u32 - 128;
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&(remaining as u16).to_le_bytes());
    let mut sum = 0u32;
    for &b in &out {
        sum = sum.rotate_right(1).wrapping_add(b as u32);
    }
    (out, sum)
}

/// Format an exFAT filesystem directly onto `w` positioned at partition offset 0.
pub fn format_exfat<W: Write + Seek>(
    w: &mut W,
    partition_bytes: u64,
    bps: u32,
    label: &str,
    volume_serial: u32,
    cluster_bytes: Option<u32>,
) -> Result<ExfatParams> {
    let p = compute_params(partition_bytes, bps, cluster_bytes)?;
    let bps_u = p.bytes_per_sector as usize;
    let spc_bytes = (p.bytes_per_sector * p.sectors_per_cluster) as usize;

    // 1. Build Main Boot Region (sectors 0..=11)
    let mut region = vec![0u8; BOOT_REGION_SECTORS as usize * bps_u];
    {
        let bs = &mut region[0..bps_u];
        bs[0..3].copy_from_slice(&[0xEB, 0x76, 0x90]);
        bs[3..11].copy_from_slice(b"EXFAT   ");
        // PartitionOffset (64..72) stays 0; VolumeLength (72..80)
        bs[72..80].copy_from_slice(&p.volume_length_sectors.to_le_bytes());
        bs[80..84].copy_from_slice(&p.fat_offset_sectors.to_le_bytes());
        bs[84..88].copy_from_slice(&p.fat_length_sectors.to_le_bytes());
        bs[88..92].copy_from_slice(&p.cluster_heap_offset_sectors.to_le_bytes());
        bs[92..96].copy_from_slice(&p.cluster_count.to_le_bytes());
        bs[96..100].copy_from_slice(&ROOT_CLUSTER.to_le_bytes());
        bs[100..104].copy_from_slice(&volume_serial.to_le_bytes());
        bs[104..106].copy_from_slice(&0x0100u16.to_le_bytes()); // exFAT 1.00
        bs[106..108].copy_from_slice(&0u16.to_le_bytes()); // VolumeFlags
        bs[108] = p.bytes_per_sector_shift;
        bs[109] = p.sectors_per_cluster_shift;
        bs[110] = 1; // NumberOfFats
        bs[111] = 0x80; // DriveSelect
        bs[112] = 0xFF; // PercentInUse (unknown)
        bs[510] = 0x55;
        bs[511] = 0xAA;
    }
    // Extended boot sectors (1..=8) end with 0xAA550000
    for s in 1..=8usize {
        let end = (s + 1) * bps_u;
        region[end - 4..end].copy_from_slice(&[0x00, 0x00, 0x55, 0xAA]);
    }
    // Boot checksum (sector 11)
    let csum = boot_checksum(&region[0..11 * bps_u]);
    let csum_bytes = csum.to_le_bytes();
    for chunk in region[11 * bps_u..12 * bps_u].chunks_exact_mut(4) {
        chunk.copy_from_slice(&csum_bytes);
    }

    // Write Main (0..12) and Backup (12..24) Boot Regions
    w.seek(SeekFrom::Start(0))?;
    w.write_all(&region)?;
    w.write_all(&region)?;

    // 2. Write FAT table (cluster 2=bitmap, 3=upcase, 4=root)
    let mut fat = vec![0u8; p.fat_length_sectors as usize * bps_u];
    fat[0..4].copy_from_slice(&0xFFFF_FFF8u32.to_le_bytes());
    fat[4..8].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    fat[(BITMAP_CLUSTER as usize) * 4..(BITMAP_CLUSTER as usize + 1) * 4]
        .copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    fat[(UPCASE_CLUSTER as usize) * 4..(UPCASE_CLUSTER as usize + 1) * 4]
        .copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    fat[(ROOT_CLUSTER as usize) * 4..(ROOT_CLUSTER as usize + 1) * 4]
        .copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    w.seek(SeekFrom::Start(p.fat_offset_sectors as u64 * p.bytes_per_sector as u64))?;
    w.write_all(&fat)?;

    // 3. Write Allocation Bitmap (cluster 2)
    let bitmap_len = (p.cluster_count as usize).div_ceil(8);
    let mut bitmap = vec![0u8; spc_bytes.max(bitmap_len)];
    // Clusters 2, 3, 4 correspond to bits 0, 1, 2
    bitmap[0] = 0b0000_0111;
    let heap_byte = p.cluster_heap_offset_sectors as u64 * p.bytes_per_sector as u64;
    w.seek(SeekFrom::Start(heap_byte))?;
    w.write_all(&bitmap[..spc_bytes])?;

    // 4. Write Up-case Table (cluster 3)
    let (upcase, upcase_sum) = build_upcase_table();
    let mut upcase_buf = vec![0u8; spc_bytes];
    let copy_len = upcase.len().min(spc_bytes);
    upcase_buf[..copy_len].copy_from_slice(&upcase[..copy_len]);
    w.seek(SeekFrom::Start(heap_byte + spc_bytes as u64))?;
    w.write_all(&upcase_buf)?;

    // 5. Write Root Directory (cluster 4)
    let mut root = vec![0u8; spc_bytes];
    // Entry 0: Allocation Bitmap (0x81)
    root[0] = 0x81;
    root[20..24].copy_from_slice(&BITMAP_CLUSTER.to_le_bytes());
    root[24..32].copy_from_slice(&(bitmap_len as u64).to_le_bytes());
    // Entry 1: Up-case Table (0x82)
    root[32] = 0x82;
    root[36..40].copy_from_slice(&upcase_sum.to_le_bytes());
    root[52..56].copy_from_slice(&UPCASE_CLUSTER.to_le_bytes());
    root[56..64].copy_from_slice(&(upcase.len() as u64).to_le_bytes());
    // Entry 2: Volume Label (0x83) — up to 11 UTF-16LE chars
    let utf16: Vec<u16> = label.encode_utf16().take(11).collect();
    root[64] = 0x83;
    root[65] = utf16.len() as u8;
    for (i, ch) in utf16.iter().enumerate() {
        root[66 + i * 2..68 + i * 2].copy_from_slice(&ch.to_le_bytes());
    }
    w.seek(SeekFrom::Start(heap_byte + 2 * spc_bytes as u64))?;
    w.write_all(&root)?;

    w.flush()?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn format_exfat_valid_regions_and_checksums() {
        let size = 64 * 1024 * 1024u64;
        let mut cur = Cursor::new(vec![0u8; size as usize]);
        let p = format_exfat(&mut cur, size, 512, "EXFATUSB", 0x1234_5678, None).unwrap();
        let data = cur.into_inner();

        assert_eq!(&data[0..3], &[0xEB, 0x76, 0x90]);
        assert_eq!(&data[3..11], b"EXFAT   ");
        assert_eq!(u16::from_le_bytes(data[104..106].try_into().unwrap()), 0x0100);
        assert_eq!(&data[510..512], &[0x55, 0xAA]);

        // BootChecksum matches sector 11
        let expected = boot_checksum(&data[0..11 * 512]);
        let stored = u32::from_le_bytes(data[11 * 512..11 * 512 + 4].try_into().unwrap());
        assert_eq!(stored, expected);

        // Backup boot region (sectors 12..24) equals main boot region (0..12)
        assert_eq!(&data[0..12 * 512], &data[12 * 512..24 * 512]);

        // Allocation bitmap marks clusters 2, 3, 4 allocated
        let heap = p.cluster_heap_offset_sectors as usize * 512;
        assert_eq!(data[heap], 0b0000_0111);

        // Root directory entries
        let spc_bytes = (p.sectors_per_cluster * p.bytes_per_sector) as usize;
        let root = heap + 2 * spc_bytes;
        assert_eq!(data[root], 0x81);
        assert_eq!(data[root + 32], 0x82);
        assert_eq!(data[root + 64], 0x83);
        assert_eq!(data[root + 65], 8); // "EXFATUSB"
    }
}
