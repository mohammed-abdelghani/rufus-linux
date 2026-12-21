//! Pure-Rust PE32/PE32+ Authenticode signature parser and SHA-256 digest
//! calculator (Microsoft Portable Executable & Authenticode Specification),
//! with optional cryptographic chain verification via `osslsigncode`.

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;

pub const WIN_CERT_TYPE_PKCS_SIGNED_DATA: u16 = 0x0002;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeKind {
    Pe32,
    Pe32Plus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WinCertificate {
    pub length: u32,
    pub revision: u16,
    pub cert_type: u16,
    pub payload_offset: usize,
    pub payload_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeAuthInfo {
    pub kind: PeKind,
    pub machine: u16,
    pub checksum: u32,
    pub authenticode_sha256: String,
    pub security_dir_offset: u32,
    pub security_dir_size: u32,
    pub certificate: Option<WinCertificate>,
}

/// Inspect a PE32/PE32+ file buffer, compute its Authenticode SHA-256 digest,
/// and parse the embedded `WIN_CERTIFICATE` entry if present.
pub fn parse_pe_authenticode(data: &[u8]) -> Result<PeAuthInfo> {
    if data.len() < 0x40 || &data[0..2] != b"MZ" {
        bail!("not a PE file (missing MZ signature)");
    }
    let pe_off = u32::from_le_bytes(data[0x3C..0x40].try_into().unwrap()) as usize;
    if pe_off.checked_add(24).is_none_or(|end| end > data.len())
        || &data[pe_off..pe_off + 4] != b"PE\0\0"
    {
        bail!("not a PE file (missing PE\\0\\0 signature)");
    }
    let coff = pe_off + 4;
    let machine = u16::from_le_bytes(data[coff..coff + 2].try_into().unwrap());
    let opt_size = u16::from_le_bytes(data[coff + 16..coff + 18].try_into().unwrap()) as usize;
    let opt = coff + 20;
    if opt.checked_add(opt_size).is_none_or(|end| end > data.len()) || opt_size < 2 {
        bail!("truncated PE optional header");
    }

    let magic = u16::from_le_bytes(data[opt..opt + 2].try_into().unwrap());
    let (kind, checksum_off, num_rva_off, dd_off) = match magic {
        0x010B => (PeKind::Pe32, opt + 64, opt + 92, opt + 96),
        0x020B => (PeKind::Pe32Plus, opt + 64, opt + 108, opt + 112),
        _ => bail!("unknown PE optional header magic 0x{magic:04x}"),
    };
    if num_rva_off + 4 > data.len() || checksum_off + 4 > data.len() {
        bail!("truncated PE optional header fields");
    }
    let checksum = u32::from_le_bytes(data[checksum_off..checksum_off + 4].try_into().unwrap());
    let num_rva = u32::from_le_bytes(data[num_rva_off..num_rva_off + 4].try_into().unwrap()) as usize;

    // IMAGE_DIRECTORY_ENTRY_SECURITY is index 4 (offset = dd_off + 4 * 8)
    let sec_entry_off = dd_off + 4 * 8;
    let (sec_off, sec_size) = if num_rva > 4 && sec_entry_off + 8 <= opt + opt_size {
        (
            u32::from_le_bytes(data[sec_entry_off..sec_entry_off + 4].try_into().unwrap()),
            u32::from_le_bytes(data[sec_entry_off + 4..sec_entry_off + 8].try_into().unwrap()),
        )
    } else {
        (0, 0)
    };

    let certificate = if sec_off > 0 && sec_size >= 8 {
        let start = sec_off as usize;
        let end = start.checked_add(sec_size as usize).context("certificate table overflow")?;
        if end > data.len() {
            bail!("certificate table extends past end of file");
        }
        let length = u32::from_le_bytes(data[start..start + 4].try_into().unwrap());
        let revision = u16::from_le_bytes(data[start + 4..start + 6].try_into().unwrap());
        let cert_type = u16::from_le_bytes(data[start + 6..start + 8].try_into().unwrap());
        let payload_len = (length as usize).saturating_sub(8);
        if start + 8 + payload_len > end {
            bail!("WIN_CERTIFICATE length exceeds security directory");
        }
        Some(WinCertificate {
            length,
            revision,
            cert_type,
            payload_offset: start + 8,
            payload_len,
        })
    } else {
        None
    };

    // Authenticode SHA-256 digest: hash entire file except
    // (1) CheckSum (4 bytes), (2) Security DataDir entry (8 bytes, if present),
    // and (3) the Certificate Table itself.
    let hash_end = if sec_off > 0 && (sec_off as usize) <= data.len() {
        sec_off as usize
    } else {
        data.len()
    };
    let mut hasher = Sha256::new();
    let mut ranges: Vec<(usize, usize)> = vec![(checksum_off, checksum_off + 4)];
    if num_rva > 4 && sec_entry_off + 8 <= opt + opt_size {
        ranges.push((sec_entry_off, sec_entry_off + 8));
    }
    ranges.sort_by_key(|r| r.0);

    let mut pos = 0usize;
    for (skip_start, skip_end) in ranges {
        if skip_start > pos && skip_start <= hash_end {
            hasher.update(&data[pos..skip_start]);
        }
        pos = skip_end.max(pos);
    }
    if pos < hash_end {
        hasher.update(&data[pos..hash_end]);
    }
    let digest = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();

    Ok(PeAuthInfo {
        kind,
        machine,
        checksum,
        authenticode_sha256: digest,
        security_dir_offset: sec_off,
        security_dir_size: sec_size,
        certificate,
    })
}

/// Optional cryptographic chain verification using system `osslsigncode`.
pub fn verify_with_osslsigncode(path: &Path) -> Result<String> {
    let out = Command::new("osslsigncode")
        .args(["verify", "-in"])
        .arg(path)
        .output()
        .context("osslsigncode not found (install osslsigncode for full certificate chain verification)")?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { "Succeeded".into() } else { stdout })
    } else {
        bail!(
            "osslsigncode verify failed ({}): {}",
            out.status,
            if stderr.is_empty() { stdout } else { stderr }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_pe32_plus(checksum: u32, cert_payload: Option<&[u8]>) -> Vec<u8> {
        let pe_off = 0x40usize;
        let opt_off = pe_off + 24;
        let opt_size = 112 + 16 * 8; // 16 data directories
        let mut buf = vec![0u8; opt_off + opt_size + 64];
        buf[0..2].copy_from_slice(b"MZ");
        buf[0x3C..0x40].copy_from_slice(&(pe_off as u32).to_le_bytes());
        buf[pe_off..pe_off + 4].copy_from_slice(b"PE\0\0");
        buf[pe_off + 4..pe_off + 6].copy_from_slice(&0x8664u16.to_le_bytes()); // x64
        buf[pe_off + 20..pe_off + 22].copy_from_slice(&(opt_size as u16).to_le_bytes());
        buf[opt_off..opt_off + 2].copy_from_slice(&0x020Bu16.to_le_bytes()); // PE32+
        buf[opt_off + 64..opt_off + 68].copy_from_slice(&checksum.to_le_bytes());
        buf[opt_off + 108..opt_off + 112].copy_from_slice(&16u32.to_le_bytes()); // NumberOfRvaAndSizes

        if let Some(payload) = cert_payload {
            let sec_off = buf.len() as u32;
            let win_cert_len = (8 + payload.len()) as u32;
            let sec_dir = opt_off + 112 + 4 * 8;
            buf[sec_dir..sec_dir + 4].copy_from_slice(&sec_off.to_le_bytes());
            buf[sec_dir + 4..sec_dir + 8].copy_from_slice(&win_cert_len.to_le_bytes());
            buf.extend_from_slice(&win_cert_len.to_le_bytes());
            buf.extend_from_slice(&0x0200u16.to_le_bytes()); // WIN_CERT_REVISION_2_0
            buf.extend_from_slice(&WIN_CERT_TYPE_PKCS_SIGNED_DATA.to_le_bytes());
            buf.extend_from_slice(payload);
        }
        buf
    }

    #[test]
    fn parses_unsigned_and_signed_pe_with_invariant_digest() {
        let unsigned = parse_pe_authenticode(&synthetic_pe32_plus(0x1111, None)).unwrap();
        assert_eq!(unsigned.kind, PeKind::Pe32Plus);
        assert_eq!(unsigned.machine, 0x8664);
        assert!(unsigned.certificate.is_none());

        let signed = parse_pe_authenticode(&synthetic_pe32_plus(0x9999, Some(b"\x30\x82\x01\x02")))
            .unwrap();
        let cert = signed.certificate.expect("expected WIN_CERTIFICATE");
        assert_eq!(cert.cert_type, WIN_CERT_TYPE_PKCS_SIGNED_DATA);
        assert_eq!(cert.payload_len, 4);

        // Changing checksum and certificate table must NOT change Authenticode digest
        assert_eq!(unsigned.authenticode_sha256, signed.authenticode_sha256);
    }

    #[test]
    fn rejects_non_pe() {
        assert!(parse_pe_authenticode(b"not a PE").is_err());
    }
}
