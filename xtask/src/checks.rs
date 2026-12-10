//! Post-write checks: partition-table golden comparison and log scanning.
//!
//! The guest emits `sfdisk -d` output between `E2E::DUMP-BEGIN`/`END`
//! markers; we normalize it (strip per-write randomness like GPT UUIDs and
//! disk signatures) and compare against committed golden files.

use anyhow::Result;
use std::fs;
use std::path::Path;

/// One normalized partition entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartEntry {
    pub index: u32,
    pub start: u64,
    pub size: u64,
    /// MBR type id or GPT type GUID (last path component kept for GPT)
    pub ptype: String,
    pub bootable: bool,
    /// GPT partition name (empty for MBR)
    pub name: String,
}

/// Normalized partition table: scheme + entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDump {
    pub scheme: String, // "dos" | "gpt" | "empty"
    pub sector_size: u64,
    pub parts: Vec<PartEntry>,
}

/// Parse `sfdisk -d` output into a normalized TableDump.
/// sfdisk prints e.g.:
///   label: gpt
///   /dev/vda1 : start=        2048, size=     1050624, type=..., uuid=..., name="..."
///   /dev/vda2 : start= ... bootable
/// Random per-write fields (uuid, disk GUID, partition unique GUIDs) are
/// dropped on purpose.
pub fn parse_sfdisk_dump(text: &str) -> TableDump {
    let mut scheme = "empty".to_string();
    let mut sector_size = 512u64;
    let mut parts = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("label:") {
            scheme = v.trim().to_string();
            continue;
        }
        if let Some(v) = l.strip_prefix("sector-size:") {
            sector_size = v.trim().parse().unwrap_or(512);
            continue;
        }
        if l.starts_with('#') || l.is_empty() || l.starts_with("device:") || l.starts_with("unit:") {
            continue;
        }
        // partition line: "/dev/xxxN : start=..., size=..., type=..., ..."
        // (metadata lines like "label-id:" also contain ':' — require start=)
        if let Some((namepart, rest)) = l.split_once(':') {
            if !rest.contains("start=") {
                continue;
            }
            let devname = namepart.trim();
            // trailing partition number
            let index: u32 = devname
                .rsplit(|c: char| c.is_ascii_digit() == false)
                .next()
                .and_then(|_| {
                    devname
                        .chars()
                        .rev()
                        .take_while(|c| c.is_ascii_digit())
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                        .parse()
                        .ok()
                })
                .unwrap_or(parts.len() as u32 + 1);
            let get = |key: &str| -> Option<String> {
                let pat = format!("{key}=");
                rest.split(',')
                    .map(str::trim)
                    .find_map(|f| f.strip_prefix(&pat).map(|s| s.trim().to_string()))
            };
            let start = get("start")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let size = get("size")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let ptype = get("type").unwrap_or_default();
            let bootable = rest.contains("bootable");
            // GPT name field: name="..."
            let name = get("name").unwrap_or_default().trim_matches('"').to_string();
            parts.push(PartEntry {
                index,
                start,
                size,
                ptype,
                bootable,
                name,
            });
        }
    }
    TableDump {
        scheme,
        sector_size,
        parts,
    }
}

/// Serialize a normalized dump in a stable, diff-friendly form — this is
/// what golden files contain.
pub fn dump_to_golden(d: &TableDump) -> String {
    let mut s = format!("scheme={} sector-size={}\n", d.scheme, d.sector_size);
    for p in &d.parts {
        s.push_str(&format!(
            "p{}: start={} size={} type={} boot={} name={}\n",
            p.index,
            p.start,
            p.size,
            p.ptype,
            if p.bootable { "yes" } else { "no" },
            p.name
        ));
    }
    s
}

/// Compare a fresh dump against a golden file's normalized text.
/// Returns Ok(()) on match, Err with a human-readable diff summary.
pub fn compare_golden(dump_text: &str, golden_path: &Path) -> Result<()> {
    let golden = fs::read_to_string(golden_path)?;
    let actual = dump_to_golden(&parse_sfdisk_dump(dump_text));
    let expected = normalize_golden(&golden);
    if actual == expected {
        return Ok(());
    }
    anyhow::bail!(
        "partition table mismatch\n--- expected (golden) ---\n{}\n--- actual ---\n{}",
        expected,
        actual
    )
}

/// Golden files are stored already-normalized; this trims whitespace and
/// drops comment lines so hand-editing is forgiving.
fn normalize_golden(text: &str) -> String {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// Extract the sfdisk dump between E2E::DUMP-BEGIN / E2E::DUMP-END markers
/// from guest serial output.
pub fn extract_dump(serial: &str) -> Option<String> {
    let begin = "E2E::DUMP-BEGIN";
    let end = "E2E::DUMP-END";
    let start = serial.find(begin)? + begin.len();
    let rest = &serial[start..];
    let stop = rest.find(end)?;
    Some(rest[..stop].trim().to_string())
}

/// Scan text (guest serial or rufus.log) for unexpected error markers.
/// Returns the offending lines (max 20).
pub fn scan_log_errors(text: &str) -> Vec<String> {
    const BAD: &[&str] = &["panicked", "ERROR:", "error:", "FATAL"];
    text.lines()
        .filter(|l| {
            let low = l.to_lowercase();
            BAD.iter().any(|b| low.contains(&b.to_lowercase()))
                // known-benign progress text
                && !low.contains("0 errors")
                && !low.contains("no error")
        })
        .take(20)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mbr_dump() {
        let dump = r#"label: dos
label-id: 0x12345678
device: /dev/vda
unit: sectors
sector-size: 512

/dev/vda1 : start=        2048, size=      1048576, type=83, bootable
/dev/vda2 : start=      1050624, size=       524288, type=83
"#;
        let d = parse_sfdisk_dump(dump);
        assert_eq!(d.scheme, "dos");
        assert_eq!(d.parts.len(), 2);
        assert_eq!(d.parts[0].start, 2048);
        assert!(d.parts[0].bootable);
        assert!(!d.parts[1].bootable);
        let golden = dump_to_golden(&d);
        assert!(golden.contains("p1: start=2048 size=1048576 type=83 boot=yes"));
        assert!(golden.contains("p2: start=1050624 size=524288 type=83 boot=no"));
    }

    #[test]
    fn parses_gpt_dump_and_drops_uuids() {
        let dump = r#"label: gpt
device: /dev/vda
unit: sectors
first-lba: 34
last-lba: 1048575
sector-size: 512

/dev/vda1 : start=        2048, size=      1048576, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, uuid=AAAA-BBBB, name="MAIN", attrs="LegacyBIOSBootable"
/dev/vda2 : start=      1052672, size=       262144, type=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7, uuid=CCCC-DDDD, name="ESP"
"#;
        let d = parse_sfdisk_dump(dump);
        assert_eq!(d.scheme, "gpt");
        assert_eq!(d.parts.len(), 2);
        assert_eq!(d.parts[0].name, "MAIN");
        assert_eq!(d.parts[1].ptype, "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7");
        let golden = dump_to_golden(&d);
        assert!(!golden.contains("AAAA-BBBB"), "uuids must not reach golden");
    }

    #[test]
    fn golden_compare_detects_mismatch() {
        let dir = std::env::temp_dir().join(format!("xtask-golden-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let golden = dir.join("g.txt");
        fs::write(&golden, "scheme=dps sector-size=512\n").unwrap();
        let dump = "label: dos\nsector-size: 512\n\n/dev/vda1 : start= 2048, size= 100, type=83, bootable\n";
        assert!(compare_golden(dump, &golden).is_err());
        fs::write(
            &golden,
            dump_to_golden(&parse_sfdisk_dump(dump)),
        )
        .unwrap();
        assert!(compare_golden(dump, &golden).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_dump_markers() {
        let serial = "noise\nE2E::DUMP-BEGIN\nlabel: dos\n/dev/vda1 : start=1\nE2E::DUMP-END\ntail\n";
        let d = extract_dump(serial).unwrap();
        assert!(d.contains("label: dos"));
        assert!(!d.contains("E2E::"));
    }

    #[test]
    fn scan_finds_panics() {
        let bad = scan_log_errors("all good\nthread 'main' panicked at src/x.rs\n");
        assert_eq!(bad.len(), 1);
        assert!(scan_log_errors("clean log\n").is_empty());
    }
}
