//! QEMU process management and firmware boot verification.
//!
//! Boot checks are *emulated*: they prove the firmware takes over the
//! display (SeaBIOS/OVMF hand off to the bootloader/kernel), detected by
//! screendump comparison over QMP. They do NOT prove an OS login works —
//! results are labeled "Emulated (QEMU)" everywhere.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const QEMU_BIN: &str = "qemu-system-x86_64";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accel {
    Kvm,
    Tcg,
}

impl Accel {
    pub fn name(self) -> &'static str {
        match self {
            Accel::Kvm => "KVM",
            Accel::Tcg => "TCG",
        }
    }
    pub fn arg(self) -> &'static str {
        match self {
            Accel::Kvm => "kvm",
            Accel::Tcg => "tcg",
        }
    }
}

/// Detect KVM availability (/dev/kvm readable+writable).
/// `E2E_ACCEL=kvm|tcg` forces a mode (useful for reproducing CI).
pub fn detect_accel() -> Accel {
    if let Ok(v) = std::env::var("E2E_ACCEL") {
        return match v.to_ascii_lowercase().as_str() {
            "kvm" => Accel::Kvm,
            "tcg" => Accel::Tcg,
            _ => Accel::Tcg,
        };
    }
    if fs::metadata("/dev/kvm")
        .map(|m| {
            use std::os::unix::fs::PermissionsExt;
            m.permissions().mode() & 0o022 == 0o022 // group/other write approx; ACL checked by open below
        })
        .unwrap_or(false)
        || std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
            .is_ok()
    {
        Accel::Kvm
    } else {
        Accel::Tcg
    }
}

pub fn qemu_version() -> String {
    Command::new(QEMU_BIN)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.lines().next().unwrap_or("").to_string())
        .unwrap_or_else(|| "qemu-system-x86_64 not found".into())
}

fn tool_version(tool: &str) -> String {
    Command::new(tool)
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| {
            String::from_utf8(o.stdout)
                .ok()
                .or_else(|| String::from_utf8(o.stderr).ok())
        })
        .map(|s| s.lines().next().unwrap_or("").trim().to_string())
        .unwrap_or_else(|| format!("{tool} not found"))
}

pub fn firmware_paths() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let seabios = [
        "/usr/share/seabios/bios-256k.bin",
        "/usr/share/qemu/bios-256k.bin",
        "/usr/share/seabios/bios.bin",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists());
    let ovmf_code = [
        "/usr/share/OVMF/OVMF_CODE_4M.fd",
        "/usr/share/OVMF/OVMF_CODE.fd",
        "/usr/share/edk2/ovmf/OVMF_CODE.4m.fd",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists());
    let ovmf_vars = [
        "/usr/share/OVMF/OVMF_VARS_4M.fd",
        "/usr/share/OVMF/OVMF_VARS.fd",
        "/usr/share/edk2/ovmf/OVMF_VARS.4m.fd",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists());
    (seabios, ovmf_code, ovmf_vars)
}

/// A running QEMU process we can poll and kill.
pub struct Vm {
    pub child: Child,
    pub qmp: Option<Qmp>,
}

impl Vm {
    pub fn wait_timeout(&mut self, dur: Duration) -> bool {
        let start = Instant::now();
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {}
                Err(_) => return true,
            }
            if start.elapsed() > dur {
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Vm {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Minimal synchronous QMP client over a unix socket.
pub struct Qmp {
    stream: UnixStream,
    reader: BufReader<UnixStream>,
    next_id: u64,
}

impl Qmp {
    pub fn connect(sock: &Path) -> Result<Self> {
        // QEMU creates the socket; wait briefly for it
        let mut stream = None;
        for _ in 0..100 {
            if let Ok(s) = UnixStream::connect(sock) {
                stream = Some(s);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let stream = stream.context("QMP socket did not appear")?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        let mut q = Qmp {
            reader: BufReader::new(stream.try_clone()?),
            stream,
            next_id: 1,
        };
        // consume greeting
        let mut line = String::new();
        q.reader.read_line(&mut line)?;
        q.cmd("qmp_capabilities", json!({}))?;
        Ok(q)
    }

    /// Execute a QMP command, return its "return" payload.
    pub fn cmd(&mut self, cmd: &str, args: Value) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let msg = json!({"execute": cmd, "arguments": args, "id": id});
        writeln!(self.stream, "{msg}").context("QMP write")?;
        self.stream.flush()?;
        loop {
            let mut line = String::new();
            let n = self.reader.read_line(&mut line)?;
            if n == 0 {
                bail!("QMP connection closed");
            }
            let v: Value = match serde_json::from_str(line.trim()) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if v.get("id").and_then(|i| i.as_u64()) != Some(id) {
                continue; // event or other response
            }
            if let Some(err) = v.get("error") {
                bail!("QMP {cmd} failed: {err}");
            }
            return Ok(v.get("return").cloned().unwrap_or(Value::Null));
        }
    }

    /// Human-monitor-command passthrough (screendump, device_del, ...).
    pub fn hmp(&mut self, command: &str) -> Result<()> {
        self.cmd("human-monitor-command", json!({"command-line": command}))?;
        Ok(())
    }

    /// Take a screendump to `path` (PPM) and return it.
    pub fn screendump(&mut self, path: &Path) -> Result<Vec<u8>> {
        self.hmp(&format!("screendump {}", path.display()))?;
        // HMP screendump writes asynchronously-ish; poll for the file
        for _ in 0..50 {
            if path.exists() {
                if let Ok(b) = fs::read(path) {
                    if b.len() > 100 {
                        return Ok(b);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        bail!("screendump did not produce {}", path.display())
    }
}

/// Hash the pixel payload of a PPM (P6) screendump.
pub fn ppm_hash(ppm: &[u8]) -> Option<u64> {
    // parse "P6\n<w> <h>\n<max>\n" header
    let mut idx = 0usize;
    let mut fields = Vec::new();
    while fields.len() < 4 {
        // skip whitespace/comments
        while idx < ppm.len() && ppm[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx < ppm.len() && ppm[idx] == b'#' {
            while idx < ppm.len() && ppm[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }
        let start = idx;
        while idx < ppm.len() && !ppm[idx].is_ascii_whitespace() {
            idx += 1;
        }
        fields.push(&ppm[start..idx]);
    }
    idx += 1; // single whitespace after maxval
    if fields.len() < 4 || fields[0] != b"P6" {
        return None;
    }
    let payload = &ppm[idx..];
    // FNV-1a over pixels
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in payload {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    Some(h)
}

/// What a boot attempt concluded.
#[derive(Debug, Clone)]
pub enum BootOutcome {
    /// display output changed after firmware handoff -> boot progressed
    Progressed { dumps: Vec<String> },
    /// display never changed -> firmware never handed off
    Stalled { dumps: Vec<String> },
    /// could not run the check (missing firmware/qemu) — skip reason
    Unavailable(String),
}

/// Boot `image` as a USB device under the given firmware and watch the
/// screendump. `firmware`: Bios | Uefi | SecureBoot (SecureBoot uses the
/// secboot OVMF build when present).
pub fn boot_check(
    image: &Path,
    firmware: &str,
    workdir: &Path,
    accel: Accel,
    timeout: Duration,
) -> BootOutcome {
    let (seabios, ovmf_code, ovmf_vars) = firmware_paths();
    let mut args: Vec<String> = vec![
        "-machine".into(),
        "pc".into(),
        "-accel".into(),
        accel.arg().into(),
        // TCG's default qemu64 CPU lacks AVX; booted ISOs with v3 userlands
        // would SIGILL. `-cpu max` exposes everything TCG implements.
        "-cpu".into(),
        match accel {
            Accel::Kvm => "host",
            Accel::Tcg => "max",
        }
        .into(),
        "-m".into(),
        "1024".into(),
        "-smp".into(),
        "1".into(),
        "-display".into(),
        "none".into(),
        "-monitor".into(),
        "none".into(),
        "-no-reboot".into(),
        "-drive".into(),
        format!("file={},format=raw,if=none,id=usb", image.display()),
        "-device".into(),
        "qemu-xhci,id=xhci".into(),
        "-device".into(),
        "usb-storage,drive=usb,bus=xhci.0,removable=on".into(),
        "-serial".into(),
        format!("file:{}", workdir.join("boot-serial.log").display()),
    ];
    match firmware {
        "bios" => {
            if let Some(b) = &seabios {
                args.push("-bios".into());
                args.push(b.display().to_string());
            }
            // default SeaBIOS is fine when -bios is omitted
        }
        "uefi" | "secureboot" => {
            let code = if firmware == "secureboot" {
                PathBuf::from("/usr/share/OVMF/OVMF_CODE_4M.secboot.fd")
                    .exists()
                    .then(|| PathBuf::from("/usr/share/OVMF/OVMF_CODE_4M.secboot.fd"))
                    .or(ovmf_code.clone())
            } else {
                ovmf_code.clone()
            };
            let Some(code) = code else {
                return BootOutcome::Unavailable(format!(
                    "no OVMF firmware found for {firmware} boot check"
                ));
            };
            let Some(vars) = ovmf_vars.clone() else {
                return BootOutcome::Unavailable("no OVMF VARS template found".into());
            };
            let vars_copy = workdir.join(format!("OVMF_VARS_{firmware}.fd"));
            if fs::copy(&vars, &vars_copy).is_err() {
                return BootOutcome::Unavailable("cannot stage OVMF VARS copy".into());
            }
            args.push("-drive".into());
            args.push(format!(
                "if=pflash,format=raw,readonly=on,file={}",
                code.display()
            ));
            args.push("-drive".into());
            args.push(format!("if=pflash,format=raw,file={}", vars_copy.display()));
        }
        _ => return BootOutcome::Unavailable(format!("unknown firmware {firmware}")),
    }

    let qmp_sock = workdir.join("qmp.sock");
    let _ = fs::remove_file(&qmp_sock);
    args.push("-qmp".into());
    args.push(format!("unix:{},server,nowait", qmp_sock.display()));

    let qemu_err = fs::File::create(workdir.join("qemu-boot-stderr.log"))
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut cmd = Command::new(QEMU_BIN);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(qemu_err);
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return BootOutcome::Unavailable(format!("qemu failed to start: {e}")),
    };
    let mut vm = Vm { child, qmp: None };
    vm.qmp = Qmp::connect(&qmp_sock).ok();

    let mut dumps: Vec<String> = Vec::new();
    let mut hashes: Vec<u64> = Vec::new();
    let start = Instant::now();
    let mut progressed = false;
    let last_dump = workdir.join("dump.ppm");
    while start.elapsed() < timeout {
        std::thread::sleep(Duration::from_secs(3));
        if vm.child.try_wait().ok().flatten().is_some() {
            break; // VM exited (e.g. kernel poweroff) — evaluate what we have
        }
        if let Some(q) = vm.qmp.as_mut() {
            let _ = fs::remove_file(&last_dump);
            if q.screendump(&last_dump).is_ok() {
                if let Ok(bytes) = fs::read(&last_dump) {
                    let name = format!("dump-{:02}.ppm", dumps.len());
                    let _ = fs::rename(&last_dump, workdir.join(&name));
                    dumps.push(name);
                    if let Some(h) = ppm_hash(&bytes) {
                        if let Some(&first) = hashes.first() {
                            if h != first {
                                progressed = true;
                            }
                        }
                        hashes.push(h);
                    }
                }
            }
        }
        if progressed && start.elapsed() > Duration::from_secs(20) {
            break; // gave it time to progress; enough evidence
        }
    }
    vm.kill();
    if progressed {
        BootOutcome::Progressed { dumps }
    } else {
        BootOutcome::Stalled { dumps }
    }
}

/// Tool/firmware versions for the report env block.
pub fn env_info(accel: Accel, rufus_version: &str, commit: &str) -> crate::report::EnvInfo {
    let krel = Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let (seabios, ovmf_code, _) = firmware_paths();
    crate::report::EnvInfo {
        accel: accel.name().into(),
        qemu_version: tool_version(QEMU_BIN),
        ovmf_version: ovmf_code
            .map(|p| format!("present ({})", p.display()))
            .unwrap_or_else(|| "missing".into()),
        seabios_version: seabios
            .map(|p| format!("present ({})", p.display()))
            .unwrap_or_else(|| "missing (qemu builtin)".into()),
        rufus_version: rufus_version.into(),
        commit: commit.into(),
        kernel: krel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ppm_hash_detects_change() {
        let a = b"P6\n2 2\n255\n".to_vec();
        let mut a = a;
        a.extend_from_slice(&[0u8; 12]);
        let mut b = a.clone();
        b[15] = 255;
        assert_eq!(ppm_hash(&a), ppm_hash(&a.clone()));
        assert_ne!(ppm_hash(&a), ppm_hash(&b));
        assert!(ppm_hash(b"not a ppm").is_none());
    }
}
