# rufus-linux

Linux command-line and desktop application for creating bootable USB drives from ISO and image files.

[![CI](https://github.com/mohammed-abdelghani/rufus-linux/actions/workflows/ci.yml/badge.svg)](https://github.com/mohammed-abdelghani/rufus-linux/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

## Overview

rufus-linux implements a Rufus-style write workflow on Linux: select a USB device, select an image, choose a partition scheme and filesystem, then write a bootable or non-bootable drive. It supports ISO contents mode, raw image writes, FreeDOS media, Windows To Go, optional persistence partitions, official ISO downloads in the GUI, and a multilingual interface.

The project is intended for users who need to create installation or recovery media on Linux. It is not a general partition manager and does not provide data recovery. It is an independent project and is not affiliated with or endorsed by the Rufus project.

## Project status and verification

The repository is a single Rust crate; the package version is defined in `Cargo.toml` and reported by `--version`. The current documentation records the state verified in this repository: source build, formatting, clippy, unit tests, license check, CLI inspection commands, ISO parsing, FAT32 file formatting, BCD generation, GUI process launch under X11 and Wayland, and the emulated end-to-end suite described below.

Every release is automatically tested in emulated environments (QEMU with SeaBIOS/OVMF, including a Secure Boot firmware variant) across supported modes, partition schemes and filesystems; see [Test results](docs/TEST-RESULTS.md) for the latest generated report. Real-hardware testing is community-driven: see the table in [Test results](docs/TEST-RESULTS.md#real-hardware-tests-submitted-by-testers). If you tested on your hardware, please submit a report — see [Testing](docs/TESTING.md#submitting-a-hardware-report).

Physical writes to real USB devices, real USB boot tests, Windows installation, Windows To Go boot, hardware bad-blocks testing, and live network downloads are not covered by automation. See [Validation on real environments](docs/validation-on-real-environments.md) for the checks that require disposable hardware or virtual machines, and [Safety and trust](docs/SAFETY.md) for which guarantees are verified by tests.

## Features

- ISO contents mode with MBR or GUID Partition Table (GPT), FAT32/NTFS/exFAT targets, boot-file installation, and optional SHA-256 verification.
- Raw image mode for `.img`, `.bin`, and gzip-compressed images.
- Non-bootable formatting, FreeDOS media, and Windows To Go pipelines.
- Optional Linux persistence partition, UEFI:NTFS trailing partition, old-BIOS fixes, Rufus MBR selection, and BIOS disk-ID options.
- GUI with device selection, image selection, download dialog, progress, cancellation, settings, log panel, and selection from 37 locales.
- CLI commands for device listing, image inspection, partition-table inspection, FAT32 file formatting, and BCD generation.

Detailed behavior is documented in [Usage](docs/05-usage.md), [CLI reference](docs/07-cli-reference.md), and [Components](docs/02-components.md).

## Architecture

```mermaid
flowchart LR
    subgraph Frontends["Frontends"]
        CLI["CLI<br/>main.rs (clap)"]
        GUI["GUI<br/>gui/mod.rs (winit X11/Wayland)"]
    end

    subgraph Engine["Write engine"]
        WRITER["engine.rs<br/>partition, format, mount, copy, boot, verify"]
        DISK["disk.rs<br/>block I/O"]
    end

    subgraph Support["Parsers and helpers"]
        TABLES["mbr.rs / gpt.rs"]
        FS["fat32.rs / iso9660.rs"]
        BOOT["bootpatch.rs / bcd.rs"]
        UTILS["device.rs / download.rs / config.rs / locale/"]
    end

    CLI -->|"parsed Options"| WRITER
    GUI -->|"worker thread + progress"| WRITER
    WRITER --> DISK
    WRITER --> TABLES
    WRITER --> FS
    WRITER --> BOOT
    WRITER --> UTILS
```

The CLI and GUI both call the same write engine. The engine handles device checks, partitioning, formatting, mounting, file copying, boot installation, and optional verification. Format-specific parsers and boot patchers remain separate modules so they can be unit tested without devices.

## Verified environments

| Platform | Build or package path | Verification |
|---|---|---|
| x86_64 Linux | `ubuntu-latest` CI build/test; native release package | CI formatting, build, clippy, tests; local release build and CLI checks passed |
| i686 Linux | release cross-build matrix | Documented in release workflow; not executed locally |
| ARMv7 Linux | release cross-build matrix | Documented in release workflow; not executed locally |
| ARM64 Linux | release cross-build matrix | Documented in release workflow; not executed locally |
| Wayland session | GUI on native Wayland (XWayland fallback) | GUI launch verified on the session Wayland display |

CI is defined in `.github/workflows/ci.yml`; release packaging is defined in `.github/workflows/release.yml`.

## Quick start

### Requirements

- Linux with X11 or Wayland for the GUI.
- Rust stable and X11 development libraries for source builds.
- Root privileges or `pkexec` for write operations.
- Optional helpers for selected features: `mkfs.ntfs`, `mkfs.exfat`, `mkfs.ext4`, `wimlib-imagex`, `ntfs-3g`, `chntpw`, `curl`, and a desktop file picker.

### Install

Build from source:

```sh
cargo build --locked --release
./target/release/rufus-linux --version
```

Expected result: the command prints the package name and version.

Prebuilt release packages are attached to each
[GitHub release](https://github.com/mohammed-abdelghani/rufus-linux/releases):

| Format | Distros / use | Architectures |
|---|---|---|
| `.tar.gz` (glibc) | any glibc >= 2.17 distro | x86_64, i686, aarch64, armv7 |
| `.tar.gz` (musl, static) | Alpine and other musl systems — **CLI only** | x86_64, i686, aarch64, armv7 |
| `.deb` | Debian, Ubuntu, derivatives | amd64, i386, arm64, armhf (+ experimental riscv64) |
| `.rpm` | Fedora, RHEL, openSUSE | x86_64, i686, aarch64, armv7hl (+ experimental riscv64) |
| `.pkg.tar.zst` | Arch Linux (`pacman -U`) | x86_64 |
| `.apk` | Alpine (`apk add --allow-untrusted`) — **CLI only** | x86_64 |
| `.AppImage` | any distro with FUSE — GUI; see note below | x86_64, aarch64 |

```sh
# examples
sudo apt install ./rufus-linux_0.3.0-5_amd64.deb
sudo dnf install ./rufus-linux-0.3.0-5.x86_64.rpm
sudo pacman -U ./rufus-linux-0.3.0-1-x86_64.pkg.tar.zst
sudo apk add --allow-untrusted ./rufus-linux-0.3.0-r1.apk
./rufus-linux-v0.3.0-x86_64.AppImage     # chmod +x first
```

Every package is installed and exercised inside a clean container of
its target distro before the release is published — the generated,
per-run results are in
[Package test results](docs/PACKAGE-TEST-RESULTS.md). "Supported"
above means the package passed that matrix; experimental arches are
labeled as such. Build and test details:
[Packaging and per-package tests](docs/PACKAGING.md).

**Verify your download** — every release ships `SHA256SUMS.txt` and
`SHA512SUMS.txt` plus a cosign-signed checksum bundle:

```sh
sha256sum -c SHA256SUMS.txt
cosign verify-blob --bundle SHA256SUMS.txt.bundle SHA256SUMS.txt
```

### AppImage note

The AppImage runs the GUI for inspection commands, but writes through
`pkexec` require the packaged install path (`/usr/bin/rufus-linux`);
use the deb/rpm/pkg/apk or tarball for write operations. Flatpak and
Snap are intentionally not shipped — their sandboxes cannot reach raw
block devices or the polkit exec action (see docs/PACKAGING.md).

### Run

List devices:

```sh
./target/release/rufus-linux list
./target/release/rufus-linux list --all
```

Inspect an image:

```sh
./target/release/rufus-linux iso-info /path/to/image.iso
```

Launch the GUI:

```sh
./target/release/rufus-linux gui
```

### Test

```sh
./test/run unit              # unit tests (main crate)
./test/run unit-xtask        # unit tests (e2e harness crate)
./test/run e2e               # emulated end-to-end matrix (needs QEMU)
cargo fmt --check
cargo clippy -- -D warnings
cargo deny check licenses
./scripts/check-docs.sh
```

Expected result: all commands exit successfully. The unit tests do not require root or real block devices; the e2e suite runs the real binary inside QEMU guests — see [Testing](docs/TESTING.md).

## Repository layout

```text
.
├── src/                  Rust source (product code only)
│   ├── gui/              graphical interface
│   └── locale/           generated localization tables
├── assets/               bundled boot assets and icons
├── packaging/            desktop entry, icon, AppStream metadata
├── docs/                 project documentation
├── scripts/              repository checks
└── test/                 ALL tests: unit, e2e harness, fixtures, goldens
    ├── run                test dispatcher (see test/README.md)
    ├── unit/              unit tests extracted from src/
    ├── e2e/               e2e fixtures, goldens, reports
    ├── package/           per-package install/upgrade test scripts
    ├── hardware-reports/  human-submitted real-hardware reports
    └── xtask/             e2e harness crate (cargo xtask)
├── .github/              CI, e2e and release workflows, issue templates
├── Cargo.toml            package metadata and dependencies
├── Cargo.lock            locked dependency graph
├── deny.toml             cargo-deny license allow-list
├── LICENSE               GPL-3.0-only text
├── README.md             project overview and documentation index
├── CONTRIBUTING.md       contribution rules
├── SECURITY.md           vulnerability reporting policy
├── ASSETS.md             third-party asset provenance
└── CHANGELOG.md          release history
```

Generated build output is under `target/`; vendored dependency material is under `vendor/`.

## Usage

Use the CLI for scripting and inspection, or the GUI for interactive media creation. Write commands are destructive and require confirmation unless `-y/--yes` is supplied. The engine refuses devices that host the running root filesystem unless `--force` is used.

Start with [Usage](docs/05-usage.md) for workflows, [Configuration reference](docs/06-configuration-reference.md) for options and settings, and [Security model](docs/08-security-model.md) for safety controls.

## Interfaces and tools

| Interface | Purpose |
|---|---|
| `rufus-linux list` | list USB/removable or all block devices |
| `rufus-linux write` | write ISO contents, raw image, non-bootable format, FreeDOS, or Windows To Go |
| `rufus-linux iso-info` | inspect ISO9660 metadata |
| `rufus-linux disk-info` | inspect MBR/GPT partition tables read-only |
| `rufus-linux gui` | launch the graphical interface |
| `rufus-linux fmt-file` | debug FAT32 file formatter |
| `rufus-linux bcd-gen` | debug BCD store generator |

See [CLI reference](docs/07-cli-reference.md) for the full command surface.

## Known limitations

- Partitioned write modes support 512-byte- and 4096-byte-sector (4Kn) devices; on 4Kn media BIOS boot is unavailable, so boot files are UEFI-only (raw/DD mode works regardless).
- NTFS, exFAT, persistence, Windows To Go, WIM splitting, and TPM bypass features depend on external helpers.
- Physical write and boot behavior still requires validation on disposable hardware.
- The RPM release metadata currently declares `GPLv3+` while the crate and license file declare GPL-3.0-only; see [Licensing](docs/10-licensing.md).

## Safety and disclaimer

rufus-linux writes partition tables, formats filesystems, flashes raw images, and can run destructive bad-blocks tests. Always verify the target device, use disposable media, and keep backups of data that must be preserved. The software is provided without warranty; users are responsible for selecting the correct device and image.

## Documentation index

| Document | Description |
|---|---|
| [rufus-linux](README.md) | project overview and documentation index |
| [Architecture](docs/01-architecture.md) | system architecture and write pipeline |
| [Components](docs/02-components.md) | source module responsibilities and interfaces |
| [Building and running](docs/03-building-and-running.md) | requirements, installation, execution, troubleshooting |
| [Development](docs/04-development.md) | repository layout, tests, CI, code conventions |
| [Usage](docs/05-usage.md) | user workflows and examples |
| [Configuration reference](docs/06-configuration-reference.md) | environment variables, CLI options, GUI settings |
| [CLI reference](docs/07-cli-reference.md) | command syntax and output behavior |
| [Security model](docs/08-security-model.md) | destructive-operation controls and reporting path |
| [Design decisions](docs/09-design-decisions.md) | architectural choices and their impact |
| [Licensing](docs/10-licensing.md) | code, asset, dependency, and release license notes |
| [Glossary](docs/11-glossary.md) | project and boot-media terminology |
| [Validation on real environments](docs/validation-on-real-environments.md) | hardware and virtual-machine checks not run in this pass |
| [Testing](docs/TESTING.md) | how to run the unit and e2e suites, read reports, add scenarios |
| [Safety and trust](docs/SAFETY.md) | verified safety guarantees, privilege model, known gaps |
| [Test results](docs/TEST-RESULTS.md) | generated emulated results and submitted hardware reports |
| [Packaging and per-package tests](docs/PACKAGING.md) | package formats, how they are built, per-package tests, verification |
| [Package test results](docs/PACKAGE-TEST-RESULTS.md) | generated per-package install/test matrix |
| [Third-party assets and their provenance](ASSETS.md) | bundled asset sources and licenses |
| [Changelog](CHANGELOG.md) | release history |
| [Contributing](CONTRIBUTING.md) | contribution rules |
| [Security Policy](SECURITY.md) | vulnerability reporting policy |

## Contributing and security

Contributions are submitted as pull requests against `main`; see [Contributing](CONTRIBUTING.md) for build, test, and review rules. Security reports should follow the [Security Policy](SECURITY.md) and use private vulnerability reporting rather than public issues.

## License

The project source code is licensed under **GPL-3.0-only**. See [LICENSE](LICENSE) for the license text. Bundled third-party assets are documented separately in [Third-party assets and their provenance](ASSETS.md) and [Licensing](docs/10-licensing.md).

## Acknowledgements

The project uses boot assets and layouts derived from documented third-party projects, including Rufus, ms-sys, Syslinux, FreeDOS, and GRUB2. See [Third-party assets and their provenance](ASSETS.md) for sources and licenses. The GUI uses Rust libraries including `winit`, `softbuffer`, `ab_glyph`, `resvg`, `rustybuzz`, and `unicode-bidi`.
