//! ISO/image manifest and verified downloads.
//!
//! ISOs are fetched once into `tests/e2e/cache/` and verified against a
//! pinned SHA-256 before use. Tests never depend on live distro servers:
//! the unit tests exercise the fetch path against a local mock HTTP server.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageEntry {
    pub id: String,
    /// https URL the image is downloaded from (may be empty for fixtures)
    #[serde(default)]
    pub url: String,
    /// pinned lowercase hex SHA-256 of the downloaded file
    pub sha256: String,
    /// expected size in bytes (0 = unknown)
    #[serde(default)]
    pub size: u64,
    /// file name inside the cache dir
    #[serde(default)]
    pub file: String,
    /// guest path of a file whose SHA-256 the harness spot-checks after the
    /// write (path inside the ISO9660 filesystem, e.g. "/boot/vmlinuz-virt")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spot_file: Option<String>,
    /// true for images that are raw .img / .img.gz rather than ISO9660
    #[serde(default)]
    pub raw: bool,
    /// true when the file is gzip-compressed raw data
    #[serde(default)]
    pub gz: bool,
    /// extra note shown in reports
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub images: Vec<ImageEntry>,
}

pub fn load_manifest(path: &Path) -> Result<Manifest> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("cannot read manifest {}", path.display()))?;
    serde_json::from_str(&text).context("manifest is not valid JSON")
}

pub fn find_image<'a>(m: &'a Manifest, id: &str) -> Result<&'a ImageEntry> {
    m.images
        .iter()
        .find(|i| i.id == id)
        .with_context(|| format!("image '{id}' not in manifest"))
}

/// SHA-256 of a file, streamed.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        use std::io::Read;
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// SHA-256 hex of an in-memory buffer.
pub fn hash_hex(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Download `url` to `dest` via curl (progress suppressed), then verify the
/// SHA-256. Any mismatch deletes the partial file and fails loudly.
pub fn download_verified(url: &str, dest: &Path, sha256: &str) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("part");
    let st = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--retry",
            "2",
            "--output",
        ])
        .arg(&tmp)
        .arg(url)
        .status()
        .context("curl is required for ISO downloads (install curl)")?;
    if !st.success() {
        let _ = fs::remove_file(&tmp);
        bail!("download failed for {url} (curl exit {st})");
    }
    let got = sha256_file(&tmp)?;
    if got != sha256.to_ascii_lowercase() {
        let _ = fs::remove_file(&tmp);
        bail!(
            "SHA-256 mismatch for {}: expected {}, got {} — download aborted",
            dest.display(),
            sha256,
            got
        );
    }
    fs::rename(&tmp, dest)?;
    Ok(())
}

/// Return the cached path of `entry`, downloading and verifying it first if
/// needed. Cached files whose hash does not match are re-downloaded once and
/// then rejected.
pub fn ensure_image(entry: &ImageEntry, cache_dir: &Path, offline: bool) -> Result<PathBuf> {
    let name = if entry.file.is_empty() {
        format!("{}.img", entry.id)
    } else {
        entry.file.clone()
    };
    let dest = cache_dir.join(&name);
    if dest.exists() {
        let got = sha256_file(&dest)?;
        if got == entry.sha256.to_ascii_lowercase() {
            return Ok(dest);
        }
        // corrupt cache entry: remove and re-download (unless offline)
        if offline {
            bail!(
                "cached {} has wrong SHA-256 and --offline was given",
                dest.display()
            );
        }
        fs::remove_file(&dest)?;
    }
    if entry.url.is_empty() {
        bail!("image '{}' has no URL and is not cached", entry.id);
    }
    if offline {
        bail!("image '{}' is not cached and --offline was given", entry.id);
    }
    download_verified(&entry.url, &dest, &entry.sha256)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Tiny one-shot HTTP server serving `body` on 127.0.0.1.
    fn mock_server(body: &'static [u8]) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes());
                let _ = s.write_all(body);
            }
        });
        (format!("http://127.0.0.1:{port}/img"), h)
    }

    #[test]
    fn download_verified_accepts_good_hash() {
        let body: &'static [u8] = b"fake-iso-bytes";
        let expected = hex(&Sha256::digest(body));
        let (url, h) = mock_server(body);
        let dir = std::env::temp_dir().join(format!("xtask-iso-{}", std::process::id()));
        let dest = dir.join("ok.img");
        download_verified(&url, &dest, &expected).unwrap();
        h.join().unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_verified_rejects_bad_hash() {
        let body: &'static [u8] = b"fake-iso-bytes";
        let (url, h) = mock_server(body);
        let dir = std::env::temp_dir().join(format!("xtask-iso-bad-{}", std::process::id()));
        let dest = dir.join("bad.img");
        let err = download_verified(&url, &dest, &"0".repeat(64)).unwrap_err();
        h.join().unwrap();
        assert!(err.to_string().contains("SHA-256 mismatch"));
        assert!(!dest.exists(), "partial download must be removed");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_image_uses_cache() {
        let dir = std::env::temp_dir().join(format!("xtask-iso-cache-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let body = b"cached";
        let f = dir.join("c.img");
        fs::write(&f, body).unwrap();
        let entry = ImageEntry {
            id: "c".into(),
            url: String::new(),
            sha256: hex(&Sha256::digest(body)),
            size: 0,
            file: "c.img".into(),
            spot_file: None,
            raw: false,
            gz: false,
            notes: String::new(),
        };
        let got = ensure_image(&entry, &dir, true).unwrap();
        assert_eq!(got, f);
        // corrupt the cache -> offline mode must fail loudly
        fs::write(&f, b"tampered").unwrap();
        assert!(ensure_image(&entry, &dir, true).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
