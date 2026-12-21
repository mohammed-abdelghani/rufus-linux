//! Pure-Rust Windows Registry Hive (`regf`) header validator and root key parser.
//!
//! Provides native validation of Windows offline registry hives (e.g. `SYSTEM`
//! extracted from `boot.wim`) including exact XOR-32 base-block checksum
//! verification and `hbin`/`nk` root-node inspection.

use anyhow::{bail, Result};

const BASE_BLOCK_SIZE: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiveHeader {
    pub seq1: u32,
    pub seq2: u32,
    pub major: u32,
    pub minor: u32,
    pub root_cell_offset: u32,
    pub hive_bins_size: u32,
    pub checksum: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyNode {
    pub name: String,
    pub subkey_count: u32,
    pub value_count: u32,
}

/// Compute the Windows Registry Hive base-block XOR-32 checksum over bytes `0..508`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn regf_checksum(header: &[u8]) -> u32 {
    let mut sum = 0u32;
    for i in (0..508).step_by(4) {
        let word = u32::from_le_bytes(header[i..i + 4].try_into().unwrap());
        sum ^= word;
    }
    if sum == 0xFFFF_FFFF {
        0xFFFF_FFFE
    } else if sum == 0 {
        1
    } else {
        sum
    }
}

/// Parse and validate a Windows Registry Hive (`regf`) base block.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_hive_header(hive: &[u8]) -> Result<HiveHeader> {
    if hive.len() < BASE_BLOCK_SIZE || &hive[0..4] != b"regf" {
        bail!("invalid registry hive (missing regf signature)");
    }
    let seq1 = u32::from_le_bytes(hive[4..8].try_into().unwrap());
    let seq2 = u32::from_le_bytes(hive[8..12].try_into().unwrap());
    if seq1 != seq2 {
        bail!("dirty registry hive (sequence mismatch: {seq1} != {seq2})");
    }
    let checksum = u32::from_le_bytes(hive[508..512].try_into().unwrap());
    let expected = regf_checksum(hive);
    if checksum != expected {
        bail!("registry hive checksum mismatch (got 0x{checksum:08x}, expected 0x{expected:08x})");
    }
    Ok(HiveHeader {
        seq1,
        seq2,
        major: u32::from_le_bytes(hive[20..24].try_into().unwrap()),
        minor: u32::from_le_bytes(hive[24..28].try_into().unwrap()),
        root_cell_offset: u32::from_le_bytes(hive[36..40].try_into().unwrap()),
        hive_bins_size: u32::from_le_bytes(hive[40..44].try_into().unwrap()),
        checksum,
    })
}

/// Read the root `nk` key node referenced by `header.root_cell_offset`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn read_root_key(hive: &[u8], header: &HiveHeader) -> Result<KeyNode> {
    let cell_off = BASE_BLOCK_SIZE
        .checked_add(header.root_cell_offset as usize)
        .ok_or_else(|| anyhow::anyhow!("root cell offset overflow"))?;
    if cell_off + 80 > hive.len() {
        bail!("root cell extends past end of hive");
    }
    let nk = &hive[cell_off + 4..]; // skip 4-byte cell size
    if &nk[0..2] != b"nk" {
        bail!("root cell is not an nk key node");
    }
    let subkey_count = u32::from_le_bytes(nk[20..24].try_into().unwrap());
    let value_count = u32::from_le_bytes(nk[36..40].try_into().unwrap());
    let name_len = u16::from_le_bytes(nk[72..74].try_into().unwrap()) as usize;
    if 76 + name_len > nk.len() {
        bail!("nk key name extends past end of hive");
    }
    let name = String::from_utf8_lossy(&nk[76..76 + name_len]).into_owned();
    Ok(KeyNode {
        name,
        subkey_count,
        value_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_hive(root_name: &str, subkeys: u32, values: u32) -> Vec<u8> {
        let mut buf = vec![0u8; BASE_BLOCK_SIZE + 4096];
        buf[0..4].copy_from_slice(b"regf");
        buf[4..8].copy_from_slice(&5u32.to_le_bytes()); // seq1
        buf[8..12].copy_from_slice(&5u32.to_le_bytes()); // seq2
        buf[20..24].copy_from_slice(&1u32.to_le_bytes()); // major
        buf[24..28].copy_from_slice(&5u32.to_le_bytes()); // minor
        let root_rel = 32u32; // after hbin header
        buf[36..40].copy_from_slice(&root_rel.to_le_bytes());
        buf[40..44].copy_from_slice(&4096u32.to_le_bytes());
        let csum = regf_checksum(&buf);
        buf[508..512].copy_from_slice(&csum.to_le_bytes());

        // hbin header
        buf[BASE_BLOCK_SIZE..BASE_BLOCK_SIZE + 4].copy_from_slice(b"hbin");
        // root nk cell
        let cell = BASE_BLOCK_SIZE + root_rel as usize;
        buf[cell..cell + 4].copy_from_slice(&(-128i32).to_le_bytes()); // allocated cell
        let nk = &mut buf[cell + 4..];
        nk[0..2].copy_from_slice(b"nk");
        nk[20..24].copy_from_slice(&subkeys.to_le_bytes());
        nk[36..40].copy_from_slice(&values.to_le_bytes());
        nk[72..74].copy_from_slice(&(root_name.len() as u16).to_le_bytes());
        nk[76..76 + root_name.len()].copy_from_slice(root_name.as_bytes());
        buf
    }

    #[test]
    fn validates_hive_checksum_and_reads_root_nk() {
        let mut hive = synthetic_hive("SYSTEM", 12, 3);
        let hdr = parse_hive_header(&hive).unwrap();
        assert_eq!(hdr.seq1, 5);
        let root = read_root_key(&hive, &hdr).unwrap();
        assert_eq!(root.name, "SYSTEM");
        assert_eq!(root.subkey_count, 12);
        assert_eq!(root.value_count, 3);

        // Corrupted checksum must fail
        hive[508] ^= 0xFF;
        assert!(parse_hive_header(&hive).is_err());
    }
}
