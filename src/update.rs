//! Release update checker querying the GitHub Releases API via `curl`.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::process::Command;

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/mohammed-abdelghani/rufus-linux/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub url: String,
    pub update_available: bool,
}

#[derive(Deserialize)]
struct ReleaseResp {
    tag_name: String,
    html_url: String,
}

/// Parse a dotted SemVer prefix (ignoring leading `v` and pre-release/build tags).
fn parse_semver(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Return true when `latest` represents a strictly newer SemVer than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Query GitHub Releases for the latest published tag and compare against `current`.
pub fn check_for_update(current: &str) -> Result<UpdateInfo> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: rufus-linux",
            LATEST_RELEASE_URL,
        ])
        .output()
        .context("curl is required for update checks (install curl)")?;
    if !out.status.success() {
        bail!(
            "update check failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let rel: ReleaseResp =
        serde_json::from_slice(&out.stdout).context("invalid JSON from GitHub Releases API")?;
    let update_available = is_newer_version(current, &rel.tag_name);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest: rel.tag_name,
        url: rel.html_url,
        update_available,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert!(is_newer_version("0.3.1", "v0.3.2"));
        assert!(is_newer_version("0.3.1", "0.4.0"));
        assert!(is_newer_version("0.3.1", "v1.0.0"));
        assert!(!is_newer_version("0.3.1", "v0.3.1"));
        assert!(!is_newer_version("0.3.1", "v0.3.0"));
        assert!(!is_newer_version("0.3.1", "invalid"));
    }
}
