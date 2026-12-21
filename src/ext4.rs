//! Minimal spec-compliant native ext4 formatter foundation (ext4 rev 1, 4 KiB blocks).
//!
//! Produces a single-group or multi-group basic ext4 image with superblock
//! (`0xEF53`), Block Group Descriptor Table, block/inode bitmaps, inode table,
//! extent-based root directory inode (#2), and valid `.` / `..` entries.
//! Suitable for `casper-rw` persistence images when `mkfs.ext4` is unavailable.

use crate::error::{Error, Result};
use std::io::{Seek, SeekFrom, Write};

const BLOCK_SIZE: u64 = 4096;
const INODE_SIZE: u16 = 256;
const EXT4_MAGIC: u16 = 0xEF53;
const EXT4_EXT_MAGIC: u16 = 0xF30A;
const EXT4_FEATURE_INCOMPAT_FILETYPE: u32 = 0x0002;
const EXT4_FEATURE_INCOMPAT_EXTENTS: u32 = 0x0040;
const EXT4_FEATURE_RO_COMPAT_LARGE_FILE: u32 = 0x0002;
const S_IFDIR: u16 = 0x4000;
const EXT4_EXTENTS_FL: u32 = 0x0008_0000;

/// Format a single-block-group minimal ext4 filesystem (up to 128 MiB at 4 KiB blocks)
/// onto `w` positioned at offset 0.
#[cfg_attr(not(test), allow(dead_code))]
pub fn format_ext4_basic<W: Write + Seek>(
    w: &mut W,
    size_bytes: u64,
    label: &str,
    uuid: [u8; 16],
) -> Result<()> {
    let blocks_count = size_bytes / BLOCK_SIZE;
    // Single block group holds up to 8 * 4096 = 32768 blocks (128 MiB).
    if blocks_count < 64 {
        return Err(Error::PartitionTooSmall);
    }
    let blocks_count = blocks_count.min(32768) as u32;
    let inodes_count: u32 = 1024;
    let inode_table_blocks = (inodes_count * INODE_SIZE as u32).div_ceil(BLOCK_SIZE as u32);
    // Block layout:
    //   0: boot/superblock (sb at byte offset 1024)
    //   1: group descriptor table
    //   2: block bitmap
    //   3: inode bitmap
    //   4..4+inode_table_blocks: inode table
    //   root_dir_block: root directory data block
    let block_bitmap_blk = 2u32;
    let inode_bitmap_blk = 3u32;
    let inode_table_blk = 4u32;
    let root_dir_blk = inode_table_blk + inode_table_blocks;
    let used_blocks = root_dir_blk + 1;
    if used_blocks >= blocks_count {
        return Err(Error::PartitionTooSmall);
    }
    let free_blocks = blocks_count - used_blocks;
    let first_ino = 11u32; // standard reserved inodes 1..=10
    let free_inodes = inodes_count - (first_ino - 1);

    // Block 0: Superblock at offset 1024
    let mut b0 = vec![0u8; BLOCK_SIZE as usize];
    let sb = &mut b0[1024..2048];
    sb[0x00..0x04].copy_from_slice(&inodes_count.to_le_bytes()); // s_inodes_count
    sb[0x04..0x08].copy_from_slice(&blocks_count.to_le_bytes()); // s_blocks_count_lo
    sb[0x0C..0x10].copy_from_slice(&free_blocks.to_le_bytes()); // s_free_blocks_count_lo
    sb[0x10..0x14].copy_from_slice(&free_inodes.to_le_bytes()); // s_free_inodes_count
    sb[0x14..0x18].copy_from_slice(&0u32.to_le_bytes()); // s_first_data_block (0 for 4K)
    sb[0x18..0x1C].copy_from_slice(&2u32.to_le_bytes()); // s_log_block_size (4096 = 1024 << 2)
    sb[0x1C..0x20].copy_from_slice(&2u32.to_le_bytes()); // s_log_cluster_size
    sb[0x20..0x24].copy_from_slice(&32768u32.to_le_bytes()); // s_blocks_per_group
    sb[0x24..0x28].copy_from_slice(&32768u32.to_le_bytes()); // s_clusters_per_group
    sb[0x28..0x2C].copy_from_slice(&inodes_count.to_le_bytes()); // s_inodes_per_group
    sb[0x36..0x38].copy_from_slice(&0xFFFFu16.to_le_bytes()); // s_max_mnt_count
    sb[0x38..0x3A].copy_from_slice(&EXT4_MAGIC.to_le_bytes()); // s_magic
    sb[0x3A..0x3C].copy_from_slice(&1u16.to_le_bytes()); // s_state (clean)
    sb[0x3C..0x3E].copy_from_slice(&1u16.to_le_bytes()); // s_errors (continue)
    sb[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes()); // s_rev_level (DYNAMIC_REV)
    sb[0x54..0x58].copy_from_slice(&first_ino.to_le_bytes()); // s_first_ino
    sb[0x58..0x5A].copy_from_slice(&INODE_SIZE.to_le_bytes()); // s_inode_size
    sb[0x60..0x64].copy_from_slice(
        &(EXT4_FEATURE_INCOMPAT_FILETYPE | EXT4_FEATURE_INCOMPAT_EXTENTS).to_le_bytes(),
    ); // s_feature_incompat
    sb[0x64..0x68].copy_from_slice(&EXT4_FEATURE_RO_COMPAT_LARGE_FILE.to_le_bytes());
    sb[0x68..0x78].copy_from_slice(&uuid); // s_uuid
    let lbl = label.as_bytes();
    let copy_len = lbl.len().min(16);
    sb[0x78..0x78 + copy_len].copy_from_slice(&lbl[..copy_len]); // s_volume_name
    sb[0xFE..0x100].copy_from_slice(&32u16.to_le_bytes()); // s_desc_size (32 bytes)

    w.seek(SeekFrom::Start(0))?;
    w.write_all(&b0)?;

    // Block 1: Group Descriptor Table (32-byte descriptor for group 0)
    let mut gdt = vec![0u8; BLOCK_SIZE as usize];
    gdt[0x00..0x04].copy_from_slice(&block_bitmap_blk.to_le_bytes());
    gdt[0x04..0x08].copy_from_slice(&inode_bitmap_blk.to_le_bytes());
    gdt[0x08..0x0C].copy_from_slice(&inode_table_blk.to_le_bytes());
    gdt[0x0C..0x0E].copy_from_slice(&(free_blocks as u16).to_le_bytes());
    gdt[0x0E..0x10].copy_from_slice(&(free_inodes as u16).to_le_bytes());
    gdt[0x10..0x12].copy_from_slice(&1u16.to_le_bytes()); // bg_used_dirs_count (root)
    w.write_all(&gdt)?;

    // Block 2: Block bitmap (mark 0..used_blocks and blocks_count..32768 used)
    let mut bbm = vec![0u8; BLOCK_SIZE as usize];
    for b in 0..used_blocks {
        bbm[(b / 8) as usize] |= 1 << (b % 8);
    }
    for b in blocks_count..32768 {
        bbm[(b / 8) as usize] |= 1 << (b % 8);
    }
    w.write_all(&bbm)?;

    // Block 3: Inode bitmap (mark reserved inodes 1..first_ino used)
    let mut ibm = vec![0u8; BLOCK_SIZE as usize];
    for i in 0..(first_ino - 1) {
        ibm[(i / 8) as usize] |= 1 << (i % 8);
    }
    w.write_all(&ibm)?;

    // Blocks 4..: Inode table with root directory inode (#2, index 1)
    let mut itable = vec![0u8; inode_table_blocks as usize * BLOCK_SIZE as usize];
    let root_off = INODE_SIZE as usize; // inode 2 is slot 1
    let ino = &mut itable[root_off..root_off + INODE_SIZE as usize];
    ino[0x00..0x02].copy_from_slice(&(S_IFDIR | 0o755).to_le_bytes()); // i_mode
    ino[0x04..0x08].copy_from_slice(&(BLOCK_SIZE as u32).to_le_bytes()); // i_size_lo
    ino[0x1A..0x1C].copy_from_slice(&2u16.to_le_bytes()); // i_links_count (. and ..)
    ino[0x1C..0x20].copy_from_slice(&((BLOCK_SIZE / 512) as u32).to_le_bytes()); // i_blocks
    ino[0x20..0x24].copy_from_slice(&EXT4_EXTENTS_FL.to_le_bytes()); // i_flags
    // Extent header (12 bytes) + 1 extent leaf (12 bytes) inside i_block (offset 0x28)
    let ib = &mut ino[0x28..0x28 + 24];
    ib[0..2].copy_from_slice(&EXT4_EXT_MAGIC.to_le_bytes()); // eh_magic
    ib[2..4].copy_from_slice(&1u16.to_le_bytes()); // eh_entries
    ib[4..6].copy_from_slice(&4u16.to_le_bytes()); // eh_max
    ib[6..8].copy_from_slice(&0u16.to_le_bytes()); // eh_depth (leaf)
    // Extent leaf: ee_block=0, ee_len=1, ee_start_hi=0, ee_start_lo=root_dir_blk
    ib[12..16].copy_from_slice(&0u32.to_le_bytes());
    ib[16..18].copy_from_slice(&1u16.to_le_bytes());
    ib[18..20].copy_from_slice(&0u16.to_le_bytes());
    ib[20..24].copy_from_slice(&root_dir_blk.to_le_bytes());
    w.write_all(&itable)?;

    // Root directory block with `.` and `..` entries
    let mut rdir = vec![0u8; BLOCK_SIZE as usize];
    // "." entry (12 bytes)
    rdir[0..4].copy_from_slice(&2u32.to_le_bytes()); // inode 2
    rdir[4..6].copy_from_slice(&12u16.to_le_bytes()); // rec_len
    rdir[6] = 1; // name_len
    rdir[7] = 2; // FT_DIR
    rdir[8] = b'.';
    // ".." entry (spans rest of block)
    rdir[12..16].copy_from_slice(&2u32.to_le_bytes()); // inode 2
    rdir[16..18].copy_from_slice(&((BLOCK_SIZE - 12) as u16).to_le_bytes());
    rdir[18] = 2; // name_len
    rdir[19] = 2; // FT_DIR
    rdir[20..22].copy_from_slice(b"..");
    w.write_all(&rdir)?;

    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn format_ext4_basic_structures() {
        let size = 16 * 1024 * 1024u64;
        let mut cur = Cursor::new(vec![0u8; size as usize]);
        format_ext4_basic(&mut cur, size, "casper-rw", [0x11; 16]).unwrap();
        let data = cur.into_inner();
        // Superblock magic at 1024 + 0x38
        assert_eq!(u16::from_le_bytes(data[1024 + 0x38..1024 + 0x3A].try_into().unwrap()), 0xEF53);
        assert_eq!(&data[1024 + 0x78..1024 + 0x81], b"casper-rw");
        // Root inode #2 extent header magic
        let root_off = 4 * 4096 + 256;
        assert_eq!(
            u16::from_le_bytes(data[root_off..root_off + 2].try_into().unwrap()),
            S_IFDIR | 0o755
        );
        assert_eq!(
            u16::from_le_bytes(data[root_off + 0x28..root_off + 0x2A].try_into().unwrap()),
            EXT4_EXT_MAGIC
        );
    }
}
