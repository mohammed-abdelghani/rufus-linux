//! Safety guard: the harness must never touch a block device (or host path)
//! it did not create itself.
//!
//! Two boundaries are enforced:
//! * host side — every file the harness writes must live under the run/cache
//!   directory; `/dev/*` nodes are rejected unless explicitly registered as a
//!   loop device the harness attached itself;
//! * guest side — inside the VM the only writable whole-disk device is the
//!   target image the harness attached for this scenario. The job CD-ROM,
//!   the input ISO CD-ROM and any other `/dev/sd*`, `/dev/nvme*`,
//!   `/dev/mmcblk*` node is off limits.

use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

/// Guard state for one harness run.
pub struct SafetyGuard {
    /// directories the harness is allowed to write under
    allowed_roots: Vec<PathBuf>,
    /// host block devices the harness itself created (loop devices);
    /// interior-mutable so `Ctx` can stay shared
    owned_devices: std::sync::Mutex<Vec<String>>,
}

impl SafetyGuard {
    pub fn new(allowed_roots: Vec<PathBuf>) -> Self {
        SafetyGuard {
            allowed_roots,
            owned_devices: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Register a host block device the harness just created (e.g. a loop
    /// device attached to a harness-owned image file).
    pub fn own_device(&self, dev: &str) {
        self.owned_devices.lock().unwrap().push(dev.to_string());
    }

    /// Validate a host-side path the harness intends to write.
    /// Rejects `/dev/*` nodes (unless registered) and anything outside the
    /// allowed roots.
    pub fn check_host_path(&self, path: &str) -> Result<()> {
        let p = Path::new(path);
        let canon = p.canonicalize().ok();
        let under_dev = canon
            .as_ref()
            .map(|c| c.starts_with("/dev"))
            .unwrap_or_else(|| path.starts_with("/dev/"));
        if under_dev {
            let owned = self.owned_devices.lock().unwrap();
            let s = canon
                .as_ref()
                .map(|c| c.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
            if !owned.iter().any(|d| d == &s || d == path) {
                bail!("refusing to touch host device {path} — not created by this harness run");
            }
            return Ok(());
        }
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()?.join(p)
        };
        let ok = self.allowed_roots.iter().any(|r| abs.starts_with(r));
        if !ok {
            bail!("refusing to write outside harness directories: {path}");
        }
        Ok(())
    }

    /// Validate the guest-side target device for a scenario.
    /// `expected` is the device node the harness attached for this run;
    /// `protected` lists nodes that must never be written (job CD, input
    /// ISO CD, the guest root disk, etc.).
    pub fn check_guest_device(expected: &str, protected: &[&str], actual: &str) -> Result<()> {
        if protected.contains(&actual) {
            bail!("refusing to write protected guest device {actual}");
        }
        // reject anything that is not the exact device the harness attached
        if actual != expected {
            bail!("refusing to write {actual}: harness attached {expected}");
        }
        // extra paranoia: never a cdrom/sr node or a whole-disk we did not make
        if actual.starts_with("/dev/sr") || actual == "/dev/sr0" || actual == "/dev/sr1" {
            bail!("refusing to write CD-ROM device {actual}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> SafetyGuard {
        SafetyGuard::new(vec![PathBuf::from("/tmp/e2e-run")])
    }

    #[test]
    fn rejects_host_block_devices() {
        let g = guard();
        for dev in [
            "/dev/sda",
            "/dev/sdb",
            "/dev/nvme0n1",
            "/dev/mmcblk0",
            "/dev/vda",
            "/dev/loop0",
            "/dev/dm-0",
        ] {
            assert!(g.check_host_path(dev).is_err(), "{dev} must be rejected");
        }
    }

    #[test]
    fn rejects_paths_outside_run_dir() {
        let g = guard();
        assert!(g.check_host_path("/etc/passwd").is_err());
        assert!(g.check_host_path("/home/user/important.img").is_err());
        assert!(g.check_host_path("/").is_err());
    }

    #[test]
    fn accepts_harness_owned_paths() {
        let g = guard();
        assert!(g.check_host_path("/tmp/e2e-run/scen/target.img").is_ok());
        assert!(g.check_host_path("/tmp/e2e-run").is_ok());
    }

    #[test]
    fn accepts_registered_loop_device() {
        let g = guard();
        g.own_device("/dev/loop7");
        assert!(g.check_host_path("/dev/loop7").is_ok());
        assert!(g.check_host_path("/dev/loop8").is_err());
    }

    #[test]
    fn guest_device_must_match_attached_target() {
        let protected = ["/dev/sr0", "/dev/sr1"];
        assert!(SafetyGuard::check_guest_device("/dev/vda", &protected, "/dev/vda").is_ok());
        assert!(SafetyGuard::check_guest_device("/dev/sda", &protected, "/dev/sda").is_ok());
        assert!(SafetyGuard::check_guest_device("/dev/vda", &protected, "/dev/sda").is_err());
        assert!(SafetyGuard::check_guest_device("/dev/sda", &protected, "/dev/sr0").is_err());
        assert!(SafetyGuard::check_guest_device("/dev/sda", &protected, "/dev/sr1").is_err());
        // whole-disk look-alikes and partitions of the wrong disk rejected
        assert!(SafetyGuard::check_guest_device("/dev/vda", &protected, "/dev/vdb").is_err());
        assert!(SafetyGuard::check_guest_device("/dev/vda", &protected, "/dev/nvme0n1").is_err());
        // the expected device itself may not be a cdrom
        assert!(SafetyGuard::check_guest_device("/dev/sr0", &protected, "/dev/sr0").is_err());
    }
}
