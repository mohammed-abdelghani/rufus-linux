# Testing

How rufus-linux is tested, what the results mean, and how to add coverage.

## Test layers

| Layer | Command | What it covers |
|---|---|---|
| Unit tests | `./test/run unit` (`cargo test --locked` underneath) | parsers (ISO9660, MBR, GPT, FAT32, BCD), boot-image patchers, layout math, locale tables, download helpers. No root or block devices needed. |
| Lint / format | `cargo clippy --locked -- -D warnings`, `cargo fmt --check` | code quality gates, run in CI on every pull request |
| License check | `cargo deny check` | dependency license allow-list |
| Docs check | `./scripts/check-docs.sh` | wording rules and documentation index consistency |
| End-to-end | `./test/run e2e` | real writes inside QEMU guests (see below) |

## End-to-end suite (`./test/run e2e`)

The e2e suite lives in `test/xtask/` (a separate crate so the main build stays
fast) and `test/e2e/`. For every scenario it:

1. creates a sparse target disk image,
2. boots the host kernel inside QEMU with a purpose-built initramfs
   (busybox, kernel modules, the `rufus-linux` binary under test and the
   external helpers it shells out to),
3. attaches the target as a virtual USB stick (qemu-xhci + usb-storage),
   NVMe or virtio-blk device, plus the input image as a second drive,
4. runs `rufus-linux write` inside the guest with real root privileges and
   real `/dev/sdX`-style device nodes,
5. dumps the partition table (`sfdisk -d`) and compares it against golden
   files in `test/e2e/golden/`,
6. runs filesystem checks (`fsck.vfat -n`, `fsck.exfat -n`, NTFS mount
   checks, `fsck.ext4` for the persistence partition),
7. mounts the result read-only and verifies file contents against the
   source image (SHA-256 spot checks, `--verify` behavior),
8. boots the written disk in a second QEMU instance — SeaBIOS for BIOS
   targets, OVMF for UEFI, OVMF with Secure Boot variables for the
   Secure Boot scenarios — and checks serial markers with fixed timeouts.

Everything runs under emulation. Results are labeled **Emulated (QEMU)**
in every report; they say nothing about physical hardware.

### Running locally

```sh
cargo build --release --locked   # the binary under test
./test/run e2e                     # quick matrix (pull-request size)
./test/run e2e --mode full         # every scenario
./test/run e2e --filter ntfs       # substring filter on scenario ids
cargo xtask --help                  # list/generate/docs subcommands
```

Requirements: QEMU (`qemu-system-x86`), SeaBIOS and OVMF firmware, busybox,
the filesystem tools the scenarios exercise (`dosfstools`, `ntfs-3g`,
`exfatprogs`, `wimtools`, `e2fsprogs`), `sfdisk`/`fdisk`, `genisoimage` or
`xorriso`, `curl`, and `/dev/kvm` for reasonable speed (TCG works with
longer timeouts). The initramfs is built automatically and cached under
`test/e2e/cache/`.

Useful flags: `--keep` preserves per-scenario artifacts (serial logs, disk
images, QEMU screenshots) under `test/e2e/cache/run/<scenario>/`;
`--report-dir DIR` chooses where `report.json`, `report.md` and
`junit.xml` are written; `--update-golden` rewrites golden partition-table
dumps after an intentional layout change.

### Reading the report

Each run writes `report.json` (machine-readable), `report.md` (human
summary) and `junit.xml` (CI-friendly). `report.md` lists every scenario
with its result, environment label and, for failures, the failing check,
expected vs actual, the last lines of the guest log and a ready-to-run
reproduction command (`./test/run e2e --filter <id> --keep`). Any failed
scenario makes the command exit non-zero.

### Retry policy

The harness retries once, and only when QEMU itself failed to start
(infrastructure flake). Check failures are never retried. Timeouts are
fixed per stage.

### Safety guard

The runner refuses to run a scenario unless the target device node is one
it created itself inside the guest (a virtual disk with the harness serial
`E2E00000001`). Unit tests in `test/xtask/src/safety.rs` prove the guard
rejects host disks.

### Canary tests

`failure-*` scenarios intentionally feed corrupt input (truncated ISO,
missing helper, wrong checksum path) and assert the harness reports
FAILURE — a broken harness can never report false success. Golden-file
mismatches are also covered by dedicated checks.

## CI

`.github/workflows/e2e.yml` runs the suite on pull requests and pushes to
`main` (quick matrix), on `workflow_dispatch` (choose quick/full, an
optional scenario filter, keep-artifacts), on release publish, and
nightly. The matrix is sharded across parallel jobs by scenario-id
prefix; each shard uploads its report and the summary job merges them,
posts the Markdown report as a pull-request comment, writes
`docs/TEST-RESULTS.md`, and fails the workflow if any scenario failed.

On GitHub-hosted runners `/dev/kvm` is normally available; the workflow
detects it and records KVM vs TCG in the report environment section.

## Per-package tests (`package-tests.yml`)

The e2e suite tests the binary; the package-tests workflow tests the
**artifacts users actually install**. One job per
package x distro x arch runs `test/package/in-container.sh` inside a
privileged container of the target distro:

- install via the native package manager (`apt`, `rpm`, `pacman`,
  `apk`, tarball extract, AppImage extract);
- file layout (binary, desktop entry, icon, metainfo, license);
- `--version`/`--help`/`ldd` (musl packages must be fully static);
- functional smoke: `list`, `iso-info` on a pinned ISO fixture, and a
  real write to a loop device verified with `fsck.vfat`;
- GUI smoke under Xvfb for GUI packages (skipped with a stated reason
  for CLI-only musl/apk packages);
- missing-helper error paths;
- uninstall cleanliness and deb/rpm upgrades from the previous release.

A separate QEMU system job installs the `.deb` on an Ubuntu cloud
image and exercises `pkexec rufus-linux helper-write` as an
unprivileged user against a virtual USB disk. Canary jobs feed a
corrupted package and a bad checksum through the same harness to prove
it reports failure.

Results carry an environment label — **Container**, **Emulated (QEMU
user-mode)** or **Emulated (QEMU system)** — and are merged into
`report.json`/`report.md`/`junit.xml` plus the generated
`docs/PACKAGE-TEST-RESULTS.md`. The release workflow gates publishing
on every required package passing; experimental packages are reported
but non-blocking. See docs/PACKAGING.md for reproducing a single test.

## Scenario coverage and exclusions

`test/xtask/src/scenario.rs` generates the matrix programmatically:

- modes: ISO contents, raw DD (`.img`, `.img.gz`), non-bootable format,
  FreeDOS, Windows To Go (synthetic WIM fixture — real Windows media is
  never redistributed);
- partition schemes: MBR, GPT;
- filesystems: FAT32, NTFS, exFAT;
- targets: BIOS (SeaBIOS), UEFI (OVMF), UEFI + Secure Boot (OVMF secboot);
- device kinds: USB mass storage, NVMe, virtio-blk, 4Kn-sector virtio;
- features: `--verify`, `--persistent`, `--badblocks`, `--old-bios-fixes`,
  Rufus-MBR toggle, disk-ID masquerade, autorun control, `--efi-only`;
- safety: root-filesystem refusal and `--force` override, confirmation
  decline, too-small target, NTFS+BIOS refusal;
- failure injection: corrupt ISO, missing helpers, device removal
  mid-write, cancel mid-write, checksum mismatch on download.

Documented exclusions:

- **NTFS/exFAT + BIOS** is refused by the engine before any write (these
  filesystems boot only through UEFI:NTFS); one scenario asserts the
  refusal.
- **4Kn-sector devices** are expected to refuse partitioned modes; raw/DD
  must still work.
- **Real Windows boot** (install.wim apply, WinPE boot, Windows To Go on
  real hardware) cannot be automated — the WTG scenarios verify the write
  pipeline and filesystem layout only.
- **Real-hardware behavior** (firmware quirks, flash controllers,
  genuine old-BIOS disk-ID handling) is out of scope for emulation; see
  the hardware-report flow below.
- **ISO downloads** are tested against a local mock server; an optional
  non-blocking live smoke test is not part of the required matrix.

## Submitting a hardware report

Real-hardware results come only from community submissions, never from
emulation. To report a test:

1. Install a release build on real hardware and perform a write with
   disposable media.
2. Open a GitHub issue using the **Hardware test report** template
   (machine model, firmware mode, Secure Boot state, USB device model,
   ISO, settings, result, notes, `rufus.log` attached).
3. A maintainer validates the report against
   `test/hardware-reports/schema.json` and converts it into
   `test/hardware-reports/*.json` with
   `scripts/hardware-report.py`.

`docs/TEST-RESULTS.md` lists these under "Real-hardware tests" separately
from the emulated results. Until reports exist it states: "No
real-hardware reports yet. Community reports welcome."
