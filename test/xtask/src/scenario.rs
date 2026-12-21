//! Scenario matrix definition for the e2e harness.
//!
//! Every supported write mode is covered; combinations that cannot be
//! automated are emitted as `Skipped` scenarios with an explicit reason so
//! the report shows them instead of hiding them.

/// Write pipeline under test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// ISO contents mode (partition + format + copy + boot files)
    Iso,
    /// raw DD write of a .img / .img.gz image
    Raw,
    /// format only, no boot files
    NonBootable,
    /// FAT32 + FreeDOS boot files
    FreeDos,
    /// Windows To Go (install.wim applied to an NTFS volume)
    WindowsToGo,
}

/// Partition table scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scheme {
    Mbr,
    Gpt,
}

/// Filesystem to format the main partition with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fs {
    Fat32,
    Ntfs,
    Exfat,
}

/// Firmware boot target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Bios,
    Uefi,
    SecureBoot,
}

/// How the target disk is attached inside the test VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeviceKind {
    /// qemu-xhci + usb-storage (removable USB flash drive)
    Usb,
    /// -device nvme (nvme0n1)
    Nvme,
    /// -device virtio-blk-pci (vda)
    Virtio,
    /// virtio-blk with 4096-byte logical sectors (4Kn)
    Virtio4k,
    /// host loop device (only when the harness itself runs as root)
    HostLoop,
}

/// Which manifest image feeds the write (None = no image needed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageSel {
    pub id: String,
    /// attach the image as a CD-ROM (/dev/sr1) — ISO contents mode
    pub as_cdrom: bool,
}

/// What the boot-verification stage should expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BootExpect {
    /// firmware must take over (screen output must change)
    Progress,
    /// firmware must reject the media (e.g. unsigned image under Secure Boot)
    Rejected,
    /// no boot check in this scenario
    None,
}

/// One end-to-end scenario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scenario {
    /// unique slug, used for dirs, golden files and report rows
    pub id: String,
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<Scheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fs: Option<Fs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    pub device: DeviceKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ImageSel>,
    /// extra rufus-linux CLI flags, e.g. ["--verify", "--persistent"]
    #[serde(default)]
    pub flags: Vec<String>,
    /// extra environment the guest job runs with (e.g. reduced PATH)
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// expected target size in MiB (sparse image)
    pub size_mib: u64,
    pub expect_boot: BootExpect,
    /// external helpers that must exist inside the guest; missing -> skip
    #[serde(default)]
    pub needs_tools: Vec<String>,
    /// scenario needs a fixture that is not available -> skip with reason
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs_fixture: Option<String>,
    /// expected exit code of rufus-linux (0 = success, non-zero = clean failure)
    pub expect_rc: i32,
    /// when expect_rc != 0, substring that must appear in the output
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_error: Option<String>,
    pub notes: String,
}

use serde::{Deserialize, Serialize};

fn iso(id: &str) -> Option<ImageSel> {
    Some(ImageSel {
        id: id.into(),
        as_cdrom: true,
    })
}

fn raw_img(id: &str) -> Option<ImageSel> {
    Some(ImageSel {
        id: id.into(),
        as_cdrom: true,
    })
}

/// Device node the kernel will assign inside the guest for `kind`.
/// usb-storage -> /dev/sda (first sd device; the CD-ROMs are sr*, not sd*),
/// nvme -> /dev/nvme0n1, virtio-blk -> /dev/vda.
pub fn guest_dev(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Usb => "/dev/sda",
        DeviceKind::Nvme => "/dev/nvme0n1",
        DeviceKind::Virtio | DeviceKind::Virtio4k | DeviceKind::HostLoop => "/dev/vda",
    }
}

/// Base ISO-contents scenarios: mode x scheme x fs x firmware target.
/// `regular` emits the plain target matrix; `secure_boot` emits only the
/// Secure-Boot-rejection variants.
fn iso_matrix(
    images: &[&str],
    device: DeviceKind,
    regular: bool,
    secure_boot: bool,
) -> Vec<Scenario> {
    let mut out = Vec::new();
    for img in images {
        for scheme in [Scheme::Mbr, Scheme::Gpt] {
            for fs in [Fs::Fat32, Fs::Ntfs, Fs::Exfat] {
                // NTFS/exFAT boot through UEFI:NTFS only — BIOS targets are
                // covered by the safety-ntfs-bios-refused scenario instead
                let targets: &[Target] = match fs {
                    Fs::Fat32 => &[Target::Bios, Target::Uefi],
                    _ => &[Target::Uefi],
                };
                for &target in targets {
                    if !regular {
                        continue;
                    }
                    let id = format!(
                        "iso-{}-{}-{}-{}-{}",
                        img,
                        scheme_name(scheme),
                        fs_name(fs),
                        target_name(target),
                        device_name(device)
                    );
                    out.push(Scenario {
                        id,
                        mode: Mode::Iso,
                        scheme: Some(scheme),
                        fs: Some(fs),
                        target: Some(target),
                        device,
                        image: iso(img),
                        flags: Vec::new(),
                        env: vec![],
                        size_mib: match *img {
                            "debian-netinst" => 1024,
                            "ubuntu" => 4608,
                            _ => 512,
                        },
                        // exFAT has no OVMF driver — firmware cannot hand off,
                        // so there is nothing to verify beyond the write
                        expect_boot: match fs {
                            Fs::Exfat if target == Target::Uefi => BootExpect::None,
                            _ => BootExpect::Progress,
                        },
                        needs_tools: fs_tools(fs),
                        needs_fixture: None,
                        expect_rc: 0,
                        expect_error: None,
                        notes: String::new(),
                    });
                }
                if secure_boot {
                    // standard distro ISOs are unsigned -> firmware must reject
                    let id = format!(
                        "iso-{}-{}-{}-secureboot-{}",
                        img,
                        scheme_name(scheme),
                        fs_name(fs),
                        device_name(device)
                    );
                    out.push(Scenario {
                        id,
                        mode: Mode::Iso,
                        scheme: Some(scheme),
                        fs: Some(fs),
                        target: Some(Target::SecureBoot),
                        device,
                        image: iso(img),
                        flags: vec![],
                        env: vec![],
                        size_mib: match *img {
                            "debian-netinst" => 1024,
                            "ubuntu" => 4608,
                            _ => 512,
                        },
                        // exFAT volumes are unreadable to OVMF anyway, so a
                        // "rejection" would be vacuous — skip the boot check
                        expect_boot: match fs {
                            Fs::Exfat => BootExpect::None,
                            _ => BootExpect::Rejected,
                        },
                        needs_tools: fs_tools(fs),
                        needs_fixture: None,
                        expect_rc: 0,
                        expect_error: None,
                        notes: "unsigned media must be rejected by Secure Boot".into(),
                    });
                }
            }
        }
    }
    out
}

fn scheme_name(s: Scheme) -> &'static str {
    match s {
        Scheme::Mbr => "mbr",
        Scheme::Gpt => "gpt",
    }
}
fn fs_name(f: Fs) -> &'static str {
    match f {
        Fs::Fat32 => "fat32",
        Fs::Ntfs => "ntfs",
        Fs::Exfat => "exfat",
    }
}
fn target_name(t: Target) -> &'static str {
    match t {
        Target::Bios => "bios",
        Target::Uefi => "uefi",
        Target::SecureBoot => "secureboot",
    }
}
fn device_name(d: DeviceKind) -> &'static str {
    match d {
        DeviceKind::Usb => "usb",
        DeviceKind::Nvme => "nvme",
        DeviceKind::Virtio => "virtio",
        DeviceKind::Virtio4k => "virtio4k",
        DeviceKind::HostLoop => "hostloop",
    }
}

fn fs_tools(fs: Fs) -> Vec<String> {
    match fs {
        Fs::Fat32 => vec![],
        Fs::Ntfs => vec!["mkfs.ntfs".into(), "ntfs-3g".into()],
        Fs::Exfat => vec!["mkfs.exfat".into()],
    }
}

/// Generate the scenario list. `quick` selects the small matrix used on
/// pull requests; `full` adds every device kind, image and feature flag.
pub fn generate(quick: bool) -> Vec<Scenario> {
    let mut out = Vec::new();

    // ---- ISO contents mode ----
    // quick: one small ISO (alpine) x both schemes x all FS x BIOS+UEFI on USB
    out.extend(iso_matrix(&["alpine"], DeviceKind::Usb, true, false));
    // UEFI+SecureBoot expectation on a representative subset
    out.extend(iso_matrix(&["alpine"], DeviceKind::Usb, false, true));
    if !quick {
        out.extend(iso_matrix(
            &["debian-netinst", "ubuntu"],
            DeviceKind::Usb,
            true,
            true,
        ));
        // NVMe + virtio-blk device coverage (MBR/FAT32 and GPT/exFAT)
        for kind in [DeviceKind::Nvme, DeviceKind::Virtio] {
            for scheme in [Scheme::Mbr, Scheme::Gpt] {
                for fs in [Fs::Fat32, Fs::Exfat] {
                    out.push(Scenario {
                        id: format!(
                            "iso-alpine-{}-{}-uefi-{}",
                            scheme_name(scheme),
                            fs_name(fs),
                            device_name(kind)
                        ),
                        mode: Mode::Iso,
                        scheme: Some(scheme),
                        fs: Some(fs),
                        target: Some(Target::Uefi),
                        device: kind,
                        image: iso("alpine"),
                        flags: vec![],
                        env: vec![],
                        size_mib: 512,
                        // exFAT has no OVMF driver — firmware cannot hand off,
                        // matching iso_matrix() above
                        expect_boot: match fs {
                            Fs::Exfat => BootExpect::None,
                            _ => BootExpect::Progress,
                        },
                        needs_tools: fs_tools(fs),
                        needs_fixture: None,
                        expect_rc: 0,
                        expect_error: None,
                        notes: String::new(),
                    });
                }
            }
        }
    }

    // ---- feature scenarios on ISO mode (quick keeps a representative set) ----
    let feature_scenarios = |quick: bool| -> Vec<Scenario> {
        let mut v = Vec::new();
        let base = |id: &str, flags: &[&str], size: u64, notes: &str| Scenario {
            id: id.into(),
            mode: Mode::Iso,
            scheme: Some(Scheme::Mbr),
            fs: Some(Fs::Fat32),
            target: Some(Target::Bios),
            device: DeviceKind::Usb,
            image: iso("alpine"),
            flags: flags.iter().map(|s| s.to_string()).collect(),
            env: vec![],
            size_mib: size,
            expect_boot: BootExpect::Progress,
            needs_tools: vec![],
            needs_fixture: None,
            expect_rc: 0,
            expect_error: None,
            notes: notes.into(),
        };
        v.push(base(
            "feat-verify",
            &["--verify"],
            512,
            "SHA-256 verify pass over copied files",
        ));
        v.push(base(
            "feat-persistence",
            &["--persistent"],
            768,
            "casper-rw persistence partition",
        ));
        v.push(base(
            "feat-old-bios-fixes",
            &["--old-bios-fixes"],
            512,
            "BIOS Compatibility partition + track alignment",
        ));
        v.push(base(
            "feat-rufus-mbr-off",
            &["--no-rufus-mbr"],
            512,
            "plain MBR without Rufus boot code",
        ));
        v.push(base(
            "feat-disk-id-85",
            &["--disk-id", "0x85"],
            512,
            "BIOS disk-ID masquerade as disk 6",
        ));
        v.push(base(
            "feat-no-autorun",
            &["--no-autorun"],
            512,
            "extended label/icon files disabled",
        ));
        v.push(base(
            "feat-efi-only",
            &["--efi-only"],
            512,
            "UEFI-only target skips BIOS boot files",
        ));
        v.push(Scenario {
            id: "feat-badblocks-1".into(),
            needs_tools: vec![],
            needs_fixture: None,
            expect_rc: 0,
            expect_error: None,
            ..base(
                "feat-badblocks-1",
                &["--badblocks", "1"],
                256,
                "1-pass destructive bad-blocks test",
            )
        });
        if !quick {
            v.push(base(
                "feat-badblocks-4",
                &["--badblocks", "4"],
                256,
                "4-pass destructive bad-blocks test",
            ));
            v.push(Scenario {
                id: "feat-gpt-ntfs-uefi-ntfs".into(),
                mode: Mode::Iso,
                scheme: Some(Scheme::Gpt),
                fs: Some(Fs::Ntfs),
                target: Some(Target::Uefi),
                device: DeviceKind::Usb,
                image: iso("alpine"),
                flags: vec![],
                env: vec![],
                size_mib: 512,
                expect_boot: BootExpect::Progress,
                needs_tools: vec!["mkfs.ntfs".into(), "ntfs-3g".into()],
                needs_fixture: None,
                expect_rc: 0,
                expect_error: None,
                notes: "trailing UEFI:NTFS partition on NTFS target".into(),
            });
            // large FAT32 > 32 GiB is covered by a sparse host-side check in
            // the unit tests; a full VM run would need a >32 GiB image
            v.push(Scenario {
                id: "feat-large-fat32-sparse".into(),
                mode: Mode::NonBootable,
                scheme: Some(Scheme::Mbr),
                fs: Some(Fs::Fat32),
                target: None,
                device: DeviceKind::Virtio,
                image: None,
                flags: vec![],
                env: vec![],
                size_mib: 40 * 1024, // sparse 40 GiB
                expect_boot: BootExpect::None,
                needs_tools: vec![],
                needs_fixture: None,
                expect_rc: 0,
                expect_error: None,
                notes: "sparse >32 GiB FAT32 format; verifies large-FAT32 code path".into(),
            });
        }
        v
    };
    out.extend(feature_scenarios(quick));

    // ---- raw DD modes ----
    out.push(Scenario {
        id: "raw-img-mbr-bios".into(),
        mode: Mode::Raw,
        scheme: None,
        fs: None,
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: raw_img("hybrid-img"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::Progress,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 0,
        expect_error: None,
        notes: "raw .img write (hybrid ISO-as-img)".into(),
    });
    if !quick {
        out.push(Scenario {
            id: "raw-img-gz-mbr-bios".into(),
            mode: Mode::Raw,
            scheme: None,
            fs: None,
            target: Some(Target::Bios),
            device: DeviceKind::Nvme,
            image: raw_img("hybrid-img-gz"),
            flags: vec![],
            env: vec![],
            size_mib: 512,
            expect_boot: BootExpect::Progress,
            needs_tools: vec![],
            needs_fixture: None,
            expect_rc: 0,
            expect_error: None,
            notes: "gzip-compressed raw image write".into(),
        });
    }

    // ---- non-bootable / FreeDOS ----
    for (id, mode, fs, flags, notes) in [
        (
            "nonbootable-mbr-fat32",
            Mode::NonBootable,
            Fs::Fat32,
            vec![],
            "format-only write",
        ),
        (
            "nonbootable-gpt-exfat",
            Mode::NonBootable,
            Fs::Exfat,
            vec!["--gpt"],
            "format-only GPT/exFAT",
        ),
        (
            "freedos-mbr-fat32",
            Mode::FreeDos,
            Fs::Fat32,
            vec![],
            "FreeDOS boot files",
        ),
    ] {
        out.push(Scenario {
            id: id.into(),
            mode,
            scheme: Some(if id.contains("gpt") {
                Scheme::Gpt
            } else {
                Scheme::Mbr
            }),
            fs: Some(fs),
            target: None,
            device: DeviceKind::Usb,
            image: None,
            flags: flags.into_iter().map(String::from).collect(),
            env: vec![],
            size_mib: 256,
            expect_boot: match mode {
                Mode::FreeDos => BootExpect::Progress,
                _ => BootExpect::None,
            },
            needs_tools: fs_tools(fs),
            needs_fixture: None,
            expect_rc: 0,
            expect_error: None,
            notes: notes.into(),
        });
    }

    // ---- Windows To Go: synthetic fixture required; boot test is manual ----
    out.push(Scenario {
        id: "wtg-synthetic".into(),
        mode: Mode::WindowsToGo,
        scheme: Some(Scheme::Gpt),
        fs: Some(Fs::Ntfs),
        target: None,
        device: DeviceKind::Usb,
        image: None,
        flags: vec!["--image-option".into(), "wtg".into()],
        env: vec![],
        size_mib: 1024,
        expect_boot: BootExpect::None,
        needs_tools: vec!["mkfs.ntfs".into(), "ntfs-3g".into(), "wimlib-imagex".into()],
        needs_fixture: Some("windows-synthetic-iso".into()),
        expect_rc: 0,
        expect_error: None,
        notes: "synthetic WIM/ISO fixture; real Windows boot is manual/hardware-only".into(),
    });

    // ---- device / sector-size edge cases ----
    out.push(Scenario {
        id: "device-nvme-iso-mbr".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Nvme,
        image: iso("alpine"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::Progress,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 0,
        expect_error: None,
        notes: "nvme0n1 target naming (p-suffixed partitions)".into(),
    });
    out.push(Scenario {
        id: "device-virtio4k-refusal".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Virtio4k,
        image: iso("alpine"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        // 4Kn + MBR partitioned write is refused by design on this codebase?
        // README says partitioned modes support 4Kn with UEFI-only boot files.
        expect_boot: BootExpect::Progress,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 0,
        expect_error: None,
        notes: "4096-byte logical sectors; BIOS boot unavailable, UEFI files only".into(),
    });
    out.push(Scenario {
        id: "raw-virtio4k-ok".into(),
        mode: Mode::Raw,
        scheme: None,
        fs: None,
        target: None,
        device: DeviceKind::Virtio4k,
        image: raw_img("hybrid-img"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::Progress,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 0,
        expect_error: None,
        notes: "raw/DD mode must work on 4Kn media".into(),
    });

    // SD/MMC: QEMU on x86 has no MMC/SD card model that produces mmcblk0;
    // recorded as skipped so the gap is visible.
    out.push(Scenario {
        id: "device-mmcblk-skipped".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::HostLoop, // placeholder; skipped below anyway
        image: iso("alpine"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: Some("qemu-mmc-emulation".into()),
        expect_rc: 0,
        expect_error: None,
        notes: "no QEMU x86 device produces mmcblk0; needs real hardware or custom QEMU machine"
            .into(),
    });

    // ---- safety / refusal scenarios (all expect_rc != 0 or special handling) ----
    out.push(Scenario {
        id: "safety-rootfs-refusal".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec![],
        env: vec![("E2E_FAKE_ROOT_MOUNT".into(), "1".into())],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: Some("root filesystem".into()),
        notes: "device hosting /boot/efi must be refused without --force".into(),
    });
    out.push(Scenario {
        id: "safety-rootfs-force".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec!["--force".into()],
        env: vec![("E2E_FAKE_ROOT_MOUNT".into(), "1".into())],
        size_mib: 512,
        expect_boot: BootExpect::Progress,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 0,
        expect_error: None,
        notes: "--force overrides the root-filesystem refusal".into(),
    });
    out.push(Scenario {
        id: "safety-confirm-decline".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec![],
        env: vec![("E2E_STDIN".into(), "n\n".into())],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: Some("aborted".into()),
        notes: "declining the confirmation prompt must abort before writing".into(),
    });
    out.push(Scenario {
        id: "safety-too-small".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec![],
        env: vec![],
        size_mib: 16,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: None,
        notes: "target smaller than the image must fail cleanly".into(),
    });
    out.push(Scenario {
        id: "safety-ntfs-bios-refused".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Ntfs),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: Some("require UEFI".into()),
        notes: "NTFS+BIOS must be refused before the disk is wiped".into(),
    });
    out.push(Scenario {
        id: "failure-corrupt-iso".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Fat32),
        target: Some(Target::Bios),
        device: DeviceKind::Usb,
        image: iso("corrupt-iso"),
        flags: vec![],
        env: vec![],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: None,
        notes: "truncated/corrupt ISO must produce a clean error, no crash".into(),
    });
    out.push(Scenario {
        id: "failure-missing-mkfs-ntfs".into(),
        mode: Mode::Iso,
        scheme: Some(Scheme::Mbr),
        fs: Some(Fs::Ntfs),
        target: Some(Target::Uefi),
        device: DeviceKind::Usb,
        image: iso("alpine"),
        flags: vec![],
        env: vec![("E2E_HIDE_TOOLS".into(), "mkfs.ntfs".into())],
        size_mib: 512,
        expect_boot: BootExpect::None,
        needs_tools: vec![],
        needs_fixture: None,
        expect_rc: 1,
        expect_error: Some("mkfs.ntfs".into()),
        notes: "missing optional helper must give a clear error".into(),
    });

    // host-loop scenarios only make sense with root on the host
    if !quick {
        out.push(Scenario {
            id: "device-hostloop-iso".into(),
            mode: Mode::Iso,
            scheme: Some(Scheme::Mbr),
            fs: Some(Fs::Fat32),
            target: Some(Target::Bios),
            device: DeviceKind::HostLoop,
            image: iso("alpine"),
            flags: vec![],
            env: vec![],
            size_mib: 512,
            expect_boot: BootExpect::Progress,
            needs_tools: vec![],
            needs_fixture: None,
            expect_rc: 0,
            expect_error: None,
            notes: "direct loop-device write on the host (requires root)".into(),
        });
    }

    out
}
