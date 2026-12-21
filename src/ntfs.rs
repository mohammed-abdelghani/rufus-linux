//! Pure-Rust NTFS Volume Boot Record (VBR/BPB) builder and parser foundation.
//!
//! Full NTFS metadata tree creation (`$MFT`, `$LogFile`, `$Bitmap`, `$UpCase`)
//! in `engine.rs` continues to call `mkfs.ntfs` for data safety; this module
//! provides verified NTFS BPB generation and read-only inspection without
//! external tools.

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtfsBpb {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub hidden_sectors: u32,
    pub total_sectors: u64,
    pub mft_lcn: u64,
    pub mft_mirr_lcn: u64,
    pub volume_serial: u64,
}

/// Build a 512-byte NTFS Volume Boot Record / BPB.
#[cfg_attr(not(test), allow(dead_code))]
pub fn build_ntfs_boot_sector(bpb: &NtfsBpb) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[0..3].copy_from_slice(&[0xEB, 0x52, 0x90]); // jump to NTFS bootstrap
    s[3..11].copy_from_slice(b"NTFS    ");
    s[11..13].copy_from_slice(&bpb.bytes_per_sector.to_le_bytes());
    s[13] = bpb.sectors_per_cluster;
    s[21] = 0xF8; // fixed disk media descriptor
    s[28..32].copy_from_slice(&bpb.hidden_sectors.to_le_bytes());
    s[40..48].copy_from_slice(&bpb.total_sectors.to_le_bytes());
    s[48..56].copy_from_slice(&bpb.mft_lcn.to_le_bytes());
    s[56..64].copy_from_slice(&bpb.mft_mirr_lcn.to_le_bytes());
    // Clusters per MFT record: -10 => 2^10 = 1024 bytes (standard NTFS)
    s[64] = (-10i8) as u8;
    // Clusters per Index Buffer: 1 cluster (4 KiB typical)
    s[68] = 1;
    s[72..80].copy_from_slice(&bpb.volume_serial.to_le_bytes());
    s[510] = 0x55;
    s[511] = 0xAA;
    s
}

/// Parse and validate an NTFS Volume Boot Record.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_ntfs_bpb(sector: &[u8]) -> Result<NtfsBpb> {
    if sector.len() < 512 || &sector[3..11] != b"NTFS    " || sector[510] != 0x55 || sector[511] != 0xAA {
        return Err(Error::BadFat32("not a valid NTFS boot sector"));
    }
    let bps = u16::from_le_bytes(sector[11..13].try_into().unwrap());
    let spc = sector[13];
    if bps == 0 || !bps.is_power_of_two() || spc == 0 {
        return Err(Error::BadFat32("invalid NTFS sector/cluster geometry"));
    }
    Ok(NtfsBpb {
        bytes_per_sector: bps,
        sectors_per_cluster: spc,
        hidden_sectors: u32::from_le_bytes(sector[28..32].try_into().unwrap()),
        total_sectors: u64::from_le_bytes(sector[40..48].try_into().unwrap()),
        mft_lcn: u64::from_le_bytes(sector[48..56].try_into().unwrap()),
        mft_mirr_lcn: u64::from_le_bytes(sector[56..64].try_into().unwrap()),
        volume_serial: u64::from_le_bytes(sector[72..80].try_into().unwrap()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntfs_bpb_round_trip() {
        let orig = NtfsBpb {
            bytes_per_sector: 512,
            sectors_per_cluster: 8,
            hidden_sectors: 2048,
            total_sectors: 1_048_576,
            mft_lcn: 4,
            mft_mirr_lcn: 2,
            volume_serial: 0x0102_0304_0506_0708,
        };
        let sec = build_ntfs_boot_sector(&orig);
        assert_eq!(parse_ntfs_bpb(&sec).unwrap(), orig);
        assert!(parse_ntfs_bpb(&[0u8; 512]).is_err());
    }
}
