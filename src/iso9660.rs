//! ISO9660 reader: volume descriptors, directory records, Rock Ridge names,
//! El Torito boot catalog parsing.

use crate::error::{Error, Result};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const SECTOR: u64 = 2048;

#[derive(Debug, Clone)]
pub struct IsoEntry {
    /// full path inside ISO, e.g. "isolinux/isolinux.bin"
    pub path: String,
    pub is_dir: bool,
    pub extent_lba: u64,
    pub size: u64,
    /// Unix mtime decoded from the ECMA-119 recording date — consumed by the
    /// "Preserve timestamps" hidden setting (Rufus parity)
    pub mtime: i64,
}

#[derive(Debug)]
pub struct IsoImage {
    pub volume_id: String,
    pub logical_block_size: u32,
    pub path_table_lba: u32,
    pub entries: Vec<IsoEntry>,
    pub boot_catalog_lba: Option<u32>,
    pub boot_images: Vec<BootImage>,
}

#[derive(Debug, Clone)]
pub struct BootImage {
    pub platform: u8, // 0=x86, 1=PPC, 2=Mac, 0xEF=UEFI
    pub bootable: bool,
    pub boot_media: u8, // 0=no emulation, 1=1.2M, 2=1.44M, 3=2.88M, 4=HD
    pub load_segment: u16,
    pub system_type: u8,
    /// virtual size in 512-byte sectors; 0 = whole image file
    pub sector_count: u16,
    pub image_lba: u32,
}

fn both32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn both16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

pub fn read_sector_at<R: Read + Seek>(r: &mut R, lba: u64, out: &mut [u8]) -> Result<()> {
    r.seek(SeekFrom::Start(lba * SECTOR))?;
    r.read_exact(out)?;
    Ok(())
}

pub struct DirRecord<'a> {
    pub len: usize,
    pub extent_lba: u64,
    pub size: u64,
    pub flags: u8,
    pub name: &'a [u8],
    pub system_use: &'a [u8],
    /// 7-byte ECMA-119 9.1.5 recording date: years since 1900, month, day,
    /// hour, minute, second, signed 15-minute timezone offset
    pub rec_date: [u8; 7],
}

pub fn parse_dir_record(buf: &[u8]) -> Result<Option<DirRecord<'_>>> {
    if buf.len() < 34 || buf[0] == 0 {
        return Ok(None);
    }
    let len = buf[0] as usize;
    if len < 34 || len > buf.len() {
        return Ok(None);
    }
    let extent_lba = both32(&buf[2..10]) as u64;
    let size = both32(&buf[10..18]) as u64;
    let flags = buf[25];
    let name_len = buf[32] as usize;
    let name_end = 33 + name_len;
    if name_end > len {
        return Err(Error::TruncatedRecord);
    }
    let name = &buf[33..name_end];
    // the identifier length already includes the ";1" version suffix; records
    // must be even-length, so a pad byte follows an odd-end identifier before
    // the system use area (ECMA-119 9.1.6)
    let su_start = (name_end + 1) & !1;
    if su_start > len {
        return Err(Error::TruncatedRecord);
    }
    Ok(Some(DirRecord {
        len,
        extent_lba,
        size,
        flags,
        name,
        system_use: &buf[su_start..len],
        rec_date: [
            buf[18], buf[19], buf[20], buf[21], buf[22], buf[23], buf[24],
        ],
    }))
}

/// Decode an ECMA-119 9.1.5 recording date (as stored in `DirRecord::rec_date`)
/// into Unix seconds.
pub fn iso_date_to_unix(d: &[u8; 7]) -> i64 {
    let year = 1900 + d[0] as i64;
    let month = (d[1] as i64).clamp(1, 12);
    let day = (d[2] as i64).clamp(1, 31);
    let secs_of_day = d[3] as i64 * 3600 + d[4] as i64 * 60 + d[5] as i64;
    // signed 15-minute offset from GMT — negative means west of Greenwich
    let tz_min = d[6] as i8 as i64 * 15;
    days_from_civil(year, month, day) * 86400 + secs_of_day - tz_min * 60
}

/// Days since 1970-01-01 for a proleptic Gregorian civil date
/// (Howard Hinnant's days_from_civil — avoids a calendar dependency).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m + 9) % 12; // March = 0
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe - 719468
}

/// Extract Rock Ridge NM entries -> display name.
/// SUSP entry layout: signature(2 bytes), length(1), version(1), payload...
pub fn rock_ridge_name(su: &[u8]) -> Option<String> {
    let mut name = String::new();
    let mut collecting = false;
    let mut i = 0usize;
    while i + 4 <= su.len() {
        let l = su[i + 2] as usize;
        if l < 4 || i + l > su.len() {
            break;
        }
        if &su[i..i + 2] == b"NM" {
            // RRIP: NM flags bit 0 = name continues in the next NM entry
            let cont = su[i + 4] & 0x01 != 0;
            if !collecting {
                name.clear();
                collecting = true;
            }
            name.push_str(&String::from_utf8_lossy(&su[i + 5..i + l]));
            if !cont {
                return Some(name);
            }
        } else if collecting {
            // NM sequence interrupted by another entry type
            collecting = false;
        }
        i += l;
    }
    if collecting {
        Some(name)
    } else {
        None
    }
}

/// Decode ISO9660 file identifier to a name.
pub fn iso_name_to_string(raw: &[u8]) -> String {
    if raw.len() == 1 && raw[0] == 0 {
        return ".".into();
    }
    if raw.len() == 1 && raw[0] == 1 {
        return "..".into();
    }
    let s = String::from_utf8_lossy(raw);
    s.split(';').next().unwrap_or("").to_string()
}

/// Parse PVD + walk directory tree + parse El Torito catalog.
pub fn parse_iso<R: Read + Seek>(r: &mut R) -> Result<IsoImage> {
    let mut sec = vec![0u8; SECTOR as usize];
    let mut pvd: Option<Vec<u8>> = None;
    for lba in 16..=19u64 {
        read_sector_at(r, lba, &mut sec)?;
        if &sec[1..6] == b"CD001" && sec[0] == 1 {
            pvd = Some(sec.clone());
            break;
        }
    }
    let pvd = pvd.ok_or(Error::NotAnIso)?;
    let volume_id = String::from_utf8_lossy(&pvd[40..72]).trim().to_string();
    let logical_block_size = u16::from_le_bytes([pvd[128], pvd[129]]) as u32;
    let path_table_lba = both32(&pvd[132..140]);
    let root_extent = both32(&pvd[158..166]) as u64;
    let root_size = both32(&pvd[166..174]) as u64;

    let mut entries = Vec::new();
    let mut stack: Vec<(u64, u64, String)> = vec![(root_extent, root_size, String::new())];
    let mut visited = 0usize;
    while let Some((lba, size, prefix)) = stack.pop() {
        visited += 1;
        if visited > 300_000 {
            return Err(Error::TooManyEntries);
        }
        let nsec = size.div_ceil(SECTOR) as usize;
        let mut data = vec![0u8; nsec * SECTOR as usize];
        r.seek(SeekFrom::Start(lba * SECTOR))?;
        r.read_exact(&mut data)?;
        let mut off = 0usize;
        while off < data.len() {
            let rec = match parse_dir_record(&data[off..]) {
                Ok(Some(r_)) => r_,
                _ => break,
            };
            off += rec.len;
            if rec.name.len() == 1 && (rec.name[0] == 0 || rec.name[0] == 1) {
                continue; // . and ..
            }
            let iso_name = iso_name_to_string(rec.name);
            let display = rock_ridge_name(rec.system_use).unwrap_or_else(|| iso_name.clone());
            let full = if prefix.is_empty() {
                display.clone()
            } else {
                format!("{prefix}/{display}")
            };
            let is_dir = rec.flags & 0x02 != 0;
            entries.push(IsoEntry {
                path: full.clone(),
                is_dir,
                extent_lba: rec.extent_lba,
                size: rec.size,
                mtime: iso_date_to_unix(&rec.rec_date),
            });
            if is_dir {
                stack.push((rec.extent_lba, rec.size, full));
            }
        }
    }

    // El Torito: boot record VD is sector 17
    let mut boot_catalog_lba = None;
    let mut boot_images = Vec::new();
    if let Ok(()) = read_sector_at(r, 17, &mut sec) {
        if &sec[1..6] == b"CD001" && sec[0] == 0 {
            let cat_lba = both32(&sec[0x47..0x4F]) as u32;
            if cat_lba != 0 {
                boot_catalog_lba = Some(cat_lba);
                let mut cat = vec![0u8; SECTOR as usize];
                if read_sector_at(r, cat_lba as u64, &mut cat).is_ok() {
                    // header at 0, validation entry; entries start at offset 32
                    let mut platform = cat[1];
                    let mut off = 32usize;
                    while off + 32 <= cat.len() {
                        let e = &cat[off..off + 32];
                        if e[0] == 0x00 && e[1..4] == [0, 0, 0] {
                            break;
                        }
                        if e[0] == 0x91 {
                            // section header: platform@1, count@2-3
                            platform = e[1];
                            off += 32;
                            continue;
                        }
                        if e[0] == 0x88 || e[0] == 0x00 {
                            let vsize = both16(&e[6..8]);
                            let lba = both32(&e[8..12]);
                            boot_images.push(BootImage {
                                platform,
                                bootable: e[0] == 0x88,
                                boot_media: e[1],
                                load_segment: both16(&e[2..4]),
                                system_type: e[4],
                                sector_count: vsize,
                                image_lba: lba,
                            });
                        }
                        off += 32;
                    }
                }
            }
        }
    }

    Ok(IsoImage {
        volume_id,
        logical_block_size,
        path_table_lba,
        entries,
        boot_catalog_lba,
        boot_images,
    })
}

/// Extract a single file's contents from the ISO to `out_path`.
pub fn extract_file<R: Read + Seek>(r: &mut R, entry: &IsoEntry, out_path: &Path) -> Result<u64> {
    if entry.is_dir {
        return Ok(0);
    }
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::fs::File::create(out_path)?;
    read_file(r, entry, &mut f)?;
    Ok(entry.size)
}

/// Stream an ISO entry into an arbitrary writer (in-memory BCD patches etc).
pub fn read_file<R: Read + Seek, W: Write>(r: &mut R, entry: &IsoEntry, out: &mut W) -> Result<()> {
    if entry.is_dir {
        return Ok(());
    }
    r.seek(SeekFrom::Start(entry.extent_lba * SECTOR))?;
    let mut remaining = entry.size;
    let mut buf = vec![0u8; 1 << 20];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        match r.read(&mut buf[..want]) {
            Ok(0) => break,
            Ok(n) => {
                out.write_all(&buf[..n])?;
                remaining -= n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../test/unit/iso9660__tests.rs"]
mod tests;
