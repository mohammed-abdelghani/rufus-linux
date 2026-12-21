//! Pure-Rust Microsoft WIM (Windows Imaging Format) v1.x header & resource parser.

use anyhow::{bail, Result};

pub const WIM_HDR_SIZE: usize = 208;
pub const WIM_FLAG_COMPRESSION: u32 = 0x0000_0002;
pub const WIM_FLAG_COMPRESS_XPRESS: u32 = 0x0002_0000;
pub const WIM_FLAG_COMPRESS_LZX: u32 = 0x0004_0000;
pub const WIM_FLAG_COMPRESS_LZMS: u32 = 0x0008_0000;
pub const WIM_RESHDR_FLAG_COMPRESSED: u8 = 0x04;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WimCompression {
    None,
    Xpress,
    Lzx,
    Lzms,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WimResHdr {
    pub size_in_wim: u64,
    pub flags: u8,
    pub offset_in_wim: u64,
    pub uncompressed_size: u64,
}

impl WimResHdr {
    pub fn is_compressed(&self) -> bool {
        self.flags & WIM_RESHDR_FLAG_COMPRESSED != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WimHeader {
    pub version: u32,
    pub flags: u32,
    pub compression: WimCompression,
    pub chunk_size: u32,
    pub guid: [u8; 16],
    pub part_number: u16,
    pub total_parts: u16,
    pub image_count: u32,
    pub offset_table: WimResHdr,
    pub xml_data: WimResHdr,
    pub boot_index: u32,
}

fn parse_reshdr(b: &[u8]) -> WimResHdr {
    let size_in_wim = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], 0]);
    let flags = b[7];
    let offset_in_wim = u64::from_le_bytes(b[8..16].try_into().unwrap());
    let uncompressed_size = u64::from_le_bytes(b[16..24].try_into().unwrap());
    WimResHdr {
        size_in_wim,
        flags,
        offset_in_wim,
        uncompressed_size,
    }
}

/// Parse a 208-byte WIM v1.x disk header (`MSWIM\0\0\0`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_wim_header(buf: &[u8]) -> Result<WimHeader> {
    if buf.len() < WIM_HDR_SIZE || &buf[0..8] != b"MSWIM\0\0\0" {
        bail!("invalid WIM header (missing MSWIM magic)");
    }
    let header_size = u32::from_le_bytes(buf[8..12].try_into().unwrap());
    if (header_size as usize) < WIM_HDR_SIZE {
        bail!("unsupported WIM header size {header_size}");
    }
    let version = u32::from_le_bytes(buf[12..16].try_into().unwrap());
    let flags = u32::from_le_bytes(buf[16..20].try_into().unwrap());
    let chunk_size = u32::from_le_bytes(buf[20..24].try_into().unwrap());
    let mut guid = [0u8; 16];
    guid.copy_from_slice(&buf[24..40]);
    let part_number = u16::from_le_bytes(buf[40..42].try_into().unwrap());
    let total_parts = u16::from_le_bytes(buf[42..44].try_into().unwrap());
    let image_count = u32::from_le_bytes(buf[44..48].try_into().unwrap());
    let offset_table = parse_reshdr(&buf[48..72]);
    let xml_data = parse_reshdr(&buf[72..96]);
    let boot_index = u32::from_le_bytes(buf[120..124].try_into().unwrap());

    let compression = if flags & WIM_FLAG_COMPRESSION == 0 {
        WimCompression::None
    } else if flags & WIM_FLAG_COMPRESS_LZMS != 0 {
        WimCompression::Lzms
    } else if flags & WIM_FLAG_COMPRESS_LZX != 0 {
        WimCompression::Lzx
    } else if flags & WIM_FLAG_COMPRESS_XPRESS != 0 {
        WimCompression::Xpress
    } else {
        WimCompression::None
    };

    Ok(WimHeader {
        version,
        flags,
        compression,
        chunk_size,
        guid,
        part_number,
        total_parts,
        image_count,
        offset_table,
        xml_data,
        boot_index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_wim_header() {
        let mut h = [0u8; WIM_HDR_SIZE];
        h[0..8].copy_from_slice(b"MSWIM\0\0\0");
        h[8..12].copy_from_slice(&(WIM_HDR_SIZE as u32).to_le_bytes());
        h[12..16].copy_from_slice(&0x0001_0D00u32.to_le_bytes());
        h[16..20].copy_from_slice(&(WIM_FLAG_COMPRESSION | WIM_FLAG_COMPRESS_LZX).to_le_bytes());
        h[20..24].copy_from_slice(&32768u32.to_le_bytes());
        h[40..42].copy_from_slice(&1u16.to_le_bytes());
        h[42..44].copy_from_slice(&1u16.to_le_bytes());
        h[44..48].copy_from_slice(&4u32.to_le_bytes());
        h[72..75].copy_from_slice(&[0x00, 0x04, 0x00]); // xml size = 1024
        h[79] = WIM_RESHDR_FLAG_COMPRESSED;
        h[120..124].copy_from_slice(&2u32.to_le_bytes()); // boot_index

        let parsed = parse_wim_header(&h).unwrap();
        assert_eq!(parsed.compression, WimCompression::Lzx);
        assert_eq!(parsed.image_count, 4);
        assert_eq!(parsed.boot_index, 2);
        assert_eq!(parsed.xml_data.size_in_wim, 1024);
        assert!(parsed.xml_data.is_compressed());
        assert!(parse_wim_header(b"bad").is_err());
    }
}
