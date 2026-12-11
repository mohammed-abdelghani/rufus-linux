//! Guest image builder: a minimal initramfs that runs rufus-linux inside
//! QEMU with real block devices and root privileges.
//!
//! The guest gets the host kernel plus the matching `/lib/modules` tree,
//! busybox, the rufus-linux binary and the external helpers the engine
//! shells out to. Everything is packed as an *uncompressed* newc cpio so a
//! rebuild takes seconds; the kernel loads it directly.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// External binaries copied into the guest (plus busybox and rufus-linux).
/// Optional tools are included only when present on the host.
const TOOLS: &[&str] = &[
    "mkfs.ntfs",
    "mkfs.exfat",
    "mkfs.vfat",
    "mkfs.ext4",
    "fsck.vfat",
    "fsck.exfat",
    "fsck.ext4",
    "ntfs-3g",
    "wimlib-imagex",
    "chntpw",
    "sfdisk",
    "fdisk",
    "partx",
    "blkid",
    "mount",
    "umount",
];

/// Locate the host kernel matching the running kernel.
pub fn host_kernel() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("E2E_KERNEL") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
        bail!("E2E_KERNEL={} is not a file", p.display());
    }
    let k = format!("/boot/vmlinuz-{}", kernel_release()?);
    let p = PathBuf::from(&k);
    // exists() is not enough: on some distros (e.g. Azure kernels on GitHub
    // runners) the file is mode 600 root:root and QEMU cannot open it.
    if p.is_file() && fs::File::open(&p).is_ok() {
        Ok(p)
    } else if p.exists() {
        bail!(
            "kernel image {k} is not readable by this user — copy it somewhere \
             readable (e.g. `sudo cp {k} /tmp/ && sudo chmod 644 /tmp/vmlinuz`) \
             and set E2E_KERNEL to the copy"
        )
    } else {
        bail!("kernel image {k} not found — the e2e guest needs the running kernel")
    }
}

fn kernel_release() -> Result<String> {
    let out = Command::new("uname").arg("-r").output()?;
    if !out.status.success() {
        bail!("uname -r failed");
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Copy `src` to `dst` preserving a leading `/` path, creating parents.
fn copy_to(src: &Path, dst: &Path) -> Result<()> {
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(src, dst).with_context(|| format!("copy {} -> {}", src.display(), dst.display()))?;
    Ok(())
}

/// Resolve the shared-library closure of `bin` via `ldd` and copy every
/// referenced library into the guest root at its absolute path.
fn copy_libs(root: &Path, bin: &Path) -> Result<()> {
    let out = Command::new("ldd").arg(bin).output()?;
    if !out.status.success() {
        return Ok(()); // static binary — nothing to copy
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        // formats: "libc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x...)"
        //          "/lib64/ld-linux-x86-64.so.2 (0x...)"
        let path = if let Some((_, rest)) = line.split_once("=>") {
            rest.split_whitespace().next().unwrap_or("")
        } else {
            line.split_whitespace().next().unwrap_or("")
        };
        if path.starts_with('/') && Path::new(path).exists() {
            copy_to(Path::new(path), &root.join(path.trim_start_matches('/')))?;
        }
    }
    Ok(())
}

/// Stage one binary (+ libs) into the guest root.
fn stage_bin(root: &Path, name: &str, search: &[&str]) -> Result<bool> {
    for dir in search {
        let cand = Path::new(dir).join(name);
        if cand.exists() {
            let dst = root.join(dir.trim_start_matches('/')).join(name);
            copy_to(&cand, &dst)?;
            copy_libs(root, &cand)?;
            return Ok(true);
        }
    }
    Ok(false)
}

const SEARCH_DIRS: &[&str] = &["/usr/sbin", "/sbin", "/usr/bin", "/bin"];

/// /init for the guest: mount pseudo-filesystems, load the drivers the
/// scenario disks need, then run /job/init-job.sh — the per-scenario job
/// files are appended to the initramfs as a second cpio archive by the
/// runner, so no job disk is needed. All output goes to serial.
const INIT_SCRIPT: &str = r#"#!/bin/busybox sh
# rufus-linux e2e guest
/bin/busybox --install -s /bin
/bin/busybox --install -s /sbin
mount -t proc none /proc
mount -t sysfs none /sys
mount -t devtmpfs none /dev
# load the drivers the scenario disks need (modules ship in /lib/modules)
for m in scsi_mod sd_mod sr_mod cdrom ata_piix usb_storage xhci_hcd xhci_pci \
         nvme nvme_core virtio_blk loop ext4 vfat exfat ntfs3 isofs \
         nls_iso8859-1 nls_cp437 \
         fuse dm_mod; do
  if modprobe "$m" 2>/tmp/modprobe.err; then
    echo "E2E::MOD $m ok"
  else
    echo "E2E::MOD $m FAIL $(cat /tmp/modprobe.err)"
  fi
done
echo "E2E::GUEST init"
dmesg | tail -30 | sed 's/^/DMESG::/'
sh /job/init-job.sh
echo "E2E::GUEST exit=$?"
sync
poweroff -f
"#;

/// Pack a per-scenario job directory into a small cpio archive that the
/// runner concatenates onto the base initramfs. `stage` must contain a
/// `job/` subtree (job/init-job.sh, ...).
pub fn write_job_cpio(stage: &Path, out: &Path) -> Result<()> {
    write_cpio(stage, out)
}

/// Build (or reuse) the initramfs. Returns the path of the cpio archive.
/// The archive is cached under `cache_dir`; a stamp file records the
/// kernel release and tool set so stale images are rebuilt.
pub fn ensure_initramfs(cache_dir: &Path, rufus_bin: &Path) -> Result<PathBuf> {
    fs::create_dir_all(cache_dir)?;
    let krel = kernel_release()?;
    let out = cache_dir.join(format!("initramfs-{krel}.cpio"));
    let stamp = cache_dir.join(format!("initramfs-{krel}.stamp"));
    // v8: decompress .ko.zst modules for busybox modprobe + nls charset
    // modules + rufus binary fingerprint in the stamp
    let bin_fp = fs::metadata(rufus_bin)
        .and_then(|m| m.modified())
        .map(|t| format!("{t:?}"))
        .unwrap_or_default();
    let stamp_data = format!("v8\n{krel}\n{}\n{bin_fp}\n", rufus_bin.display());
    if out.exists()
        && stamp.exists()
        && fs::read_to_string(&stamp).ok().as_deref() == Some(stamp_data.as_str())
    {
        return Ok(out);
    }

    let root = cache_dir.join(format!("initramfs-root-{krel}"));
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    for d in [
        "bin", "sbin", "usr/bin", "usr/sbin", "lib", "lib64", "etc", "proc", "sys", "dev", "tmp",
        "mnt", "job",
    ] {
        fs::create_dir_all(root.join(d))?;
    }

    // busybox first (provides sh, mount, coreutils applets)
    let busy = which("busybox").context("busybox is required to build the e2e guest")?;
    copy_to(&busy, &root.join("bin/busybox"))?;
    copy_libs(&root, &busy)?;

    // rufus-linux under test
    copy_to(rufus_bin, &root.join("usr/bin/rufus-linux"))?;
    copy_libs(&root, rufus_bin)?;

    // external helpers (skip the ones missing on the host — scenarios that
    // need them are skipped with a reason by the runner)
    for t in TOOLS {
        let _ = stage_bin(&root, t, SEARCH_DIRS);
    }

    // kernel modules for this kernel release
    let modules_src = PathBuf::from(format!("/lib/modules/{krel}"));
    if modules_src.exists() {
        copy_tree(&modules_src, &root.join("lib/modules").join(&krel))?;
        decompress_zstd_modules(&root.join("lib/modules").join(&krel))?;
    } else {
        bail!(
            "kernel modules for {krel} not found at {}",
            modules_src.display()
        );
    }

    fs::write(root.join("init"), INIT_SCRIPT)?;
    // /init must be executable; cpio records the mode from the file
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("init"), fs::Permissions::from_mode(0o755))?;
    }

    write_cpio(&root, &out)?;
    fs::write(&stamp, stamp_data)?;
    // keep the staging dir? remove to save space — rebuild is cheap enough
    // only when stamp changes; keep it for debugging via E2E_KEEP_ROOT=1
    if std::env::var("E2E_KEEP_ROOT").is_err() {
        let _ = fs::remove_dir_all(&root);
    }
    Ok(out)
}

/// Look up a binary on the standard tool paths (used by the runner to
/// decide whether a scenario's required helpers exist).
pub fn tool_on_path(name: &str) -> bool {
    which(name).is_some()
}

fn which(name: &str) -> Option<PathBuf> {
    for d in SEARCH_DIRS {
        let p = Path::new(d).join(name);
        if p.exists() {
            return Some(p);
        }
    }
    // PATH fallback
    if let Ok(path) = std::env::var("PATH") {
        for d in path.split(':') {
            let p = Path::new(d).join(name);
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let s = e.path();
        let d = dst.join(e.file_name());
        let ft = e.file_type()?;
        if ft.is_dir() {
            copy_tree(&s, &d)?;
        } else if ft.is_symlink() {
            let target = fs::read_link(&s)?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &d)?;
        } else {
            fs::copy(&s, &d)?;
        }
    }
    Ok(())
}

/// Newer runner kernels ship modules zstd-compressed (`.ko.zst`). The
/// busybox `modprobe` inside the guest only understands gzip, so it
/// passes the compressed bytes to the kernel which rejects them with
/// "invalid module format". Decompress every `.ko.zst` to `.ko` here on
/// the host and point the text `modules.dep` index at the new names
/// (busybox does not read the binary `modules.dep.bin`).
fn decompress_zstd_modules(modules_dir: &Path) -> Result<()> {
    let mut zst = vec![];
    collect_suffix(modules_dir, ".ko.zst", &mut zst)?;
    if zst.is_empty() {
        return Ok(());
    }
    for f in &zst {
        let plain = f.with_extension(""); // strips ".zst" -> ".ko"
        let out = Command::new("zstd")
            .args(["-d", "-f", "--rm"])
            .arg(f)
            .arg("-o")
            .arg(&plain)
            .output()
            .context("running zstd -d on kernel module")?;
        if !out.status.success() {
            bail!(
                "zstd -d {} failed: {}",
                f.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    // rewrite the depmod text index so modprobe finds the .ko files
    // (busybox reads modules.dep, not the binary modules.dep.bin)
    for cand in find_files(modules_dir, "modules.dep") {
        if let Ok(txt) = fs::read_to_string(&cand) {
            fs::write(&cand, txt.replace(".ko.zst", ".ko"))?;
        }
    }
    Ok(())
}

fn collect_suffix(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            collect_suffix(&p, suffix, out)?;
        } else if p.to_string_lossy().ends_with(suffix) {
            out.push(p);
        }
    }
    Ok(())
}

fn find_files(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                v.extend(find_files(&p, name));
            } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                v.push(p);
            }
        }
    }
    v
}

/// Write a newc-format cpio archive (uncompressed) of `root`.
fn write_cpio(root: &Path, out: &Path) -> Result<()> {
    use std::io::{Seek, Write};
    let mut f = fs::File::create(out)?;
    let mut files: Vec<PathBuf> = vec![PathBuf::new()]; // "." root entry
    collect(root, root, &mut files)?;
    files.sort();
    for rel in &files {
        let abs = root.join(rel);
        let name = if rel.as_os_str().is_empty() {
            ".".to_string()
        } else {
            rel.to_string_lossy().replace('\\', "/")
        };
        let md = fs::symlink_metadata(&abs)?;
        let mode: u32 = {
            use std::os::unix::fs::PermissionsExt;
            md.permissions().mode() & 0o7777
        };
        let (ino, file_type) = if md.file_type().is_dir() {
            (0, 0o040000u32) // S_IFDIR
        } else if md.file_type().is_symlink() {
            (0, 0o120000u32) // S_IFLNK
        } else {
            (0, 0o100000u32) // S_IFREG
        };
        let size = if md.file_type().is_symlink() {
            fs::read_link(&abs)?.to_string_lossy().len() as u32
        } else if md.file_type().is_file() {
            md.len() as u32
        } else {
            0
        };
        // newc header: magic + ino,mode,uid,gid,nlink,mtime,filesize,
        // devmajor,devminor,rdevmajor,rdevminor,namesize,check (13 fields)
        let hdr = format!(
            "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
            ino,
            file_type | mode,
            0, // uid
            0, // gid
            1, // nlink
            0, // mtime
            size,
            0,
            0,
            0,
            0,
            name.len() as u32 + 1,
            0 // check (ignored by the kernel unpacker)
        );
        f.write_all(hdr.as_bytes())?;
        f.write_all(name.as_bytes())?;
        f.write_all(&[0])?;
        // pad to 4-byte boundary
        let pad = (4 - ((hdr.len() + name.len() + 1) % 4)) % 4;
        f.write_all(&vec![0u8; pad])?;
        if md.file_type().is_symlink() {
            let t = fs::read_link(&abs)?;
            let tb = t.to_string_lossy().as_bytes().to_vec();
            f.write_all(&tb)?;
            let pad = (4 - (tb.len() % 4)) % 4;
            f.write_all(&vec![0u8; pad])?;
        } else if md.file_type().is_file() {
            let mut src = fs::File::open(&abs)?;
            std::io::copy(&mut src, &mut f)?;
            let pad = (4 - ((size as usize) % 4)) % 4;
            f.write_all(&vec![0u8; pad])?;
        }
    }
    // TRAILER!!!
    let name = "TRAILER!!!";
    let hdr = format!(
        "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
        0,
        0o010000u32, // S_IFREG
        0,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
        11,
        0
    );
    f.write_all(hdr.as_bytes())?;
    f.write_all(name.as_bytes())?;
    f.write_all(&[0])?;
    let total = hdr.len() + name.len() + 1;
    let pad = (4 - (total % 4)) % 4;
    f.write_all(&vec![0u8; pad])?;
    // pad to 512
    let pos = f.stream_position()?;
    let pad2 = (512 - (pos % 512)) % 512;
    f.write_all(&vec![0u8; pad2 as usize])?;
    f.flush()?;
    Ok(())
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let rel = p.strip_prefix(root)?.to_path_buf();
        out.push(rel.clone());
        if e.file_type()?.is_dir() {
            collect(root, &p, out)?;
        }
    }
    Ok(())
}
