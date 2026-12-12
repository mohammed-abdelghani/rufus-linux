# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1] - 2026-12-12

### Changed

- The GUI window now runs with client-side decorations: a custom 30px
  caption bar with app icon/title, Windows-style minimize, maximize/
  restore and close buttons (hover states, red close), drag-to-move,
  and double-click maximise. On Wayland compositors that refuse CSD the
  native server-side frame is kept automatically.
- Button, combo and text-field labels are vertically centred using real
  font metrics instead of fixed offsets, at any widget height.
- The Hebrew (he-IL) locale is no longer shipped; the language list is
  now 37 locales (English plus 36 translations). RTL locales are Arabic
  and Persian. Saved he-IL settings fall back to English.
- All test suites moved under `test/` (unit, e2e fixtures and goldens,
  package scripts, hardware reports, and the `xtask` harness crate);
  `./test/run` is the single test dispatcher.

### Docs

- Documentation updated for the caption bar, locale count, and the
  `test/` layout; `scripts/check-docs.sh` passes.

## [0.3.0] - 2026-12-12

### Added

- New package formats: static musl tarballs (x86_64, i686, aarch64,
  armv7) for Alpine and other musl systems; Arch Linux `.pkg.tar.zst`
  plus an AUR-ready source PKGBUILD in `packaging/aur/`; Alpine `.apk`
  via `packaging/alpine/APKBUILD`; AppImage (x86_64, aarch64) built
  with a hash-pinned type2-runtime.
- Experimental architecture: riscv64 glibc builds (tarball + deb +
  rpm, glibc floor 2.27 — zig's minimum for that target), labeled
  experimental until their package tests pass. ppc64le was attempted
  and dropped: zig 0.17.1 cannot link its glibc unwind library.
- Per-package test pipeline (`.github/workflows/package-tests.yml` +
  `tests/package/`): every release artifact is installed and exercised
  inside a clean container of its target distro — native package
  manager install, file layout, `--version`/`--help`/`ldd` (static
  check for musl), `list`/`iso-info`/write-to-loop+`fsck.vfat` smoke,
  Xvfb GUI smoke, missing-helper errors, uninstall cleanliness, and
  deb/rpm upgrades from the previous release. A QEMU system job tests
  the `pkexec helper-write` path on a real (emulated) distro, and
  canary jobs prove the harness fails on corrupted packages.
- SHA-256 **and** SHA-512 checksum manifests for every release asset,
  a cosign keyless signature over `SHA256SUMS.txt`, and SLSA build
  provenance attestations for all assets.
- `gui` cargo feature: GUI dependencies are optional so musl builds
  produce a fully static CLI binary (`--no-default-features`). The GUI
  cannot be statically linked (softbuffer -> tiny-xlib -> libX11), so
  musl/apk packages are honestly CLI-only.
- `scripts/check-version.sh` fails the build if Cargo.toml, PKGBUILD,
  APKBUILD and metainfo versions disagree.

### Changed

- The release workflow now builds all formats via the reusable
  `build.yml`, uploads a draft release, verifies SHA-256/SHA-512
  checksums, runs the per-package matrix and the full e2e suite
  against the draft's exact artifacts, and only then publishes. Any
  gate failure leaves the release as a draft and opens a
  `release-failure` issue.
- PR CI now runs the package smoke subset against the built artifacts.
- Hardware-test-report issue template, JSON schema and converter gained
  a "package format and distro" field.

### Docs

- docs/PACKAGING.md: formats, build pipeline, per-package tests,
  checksum/signature verification, reproducibility notes.
- docs/PACKAGE-TEST-RESULTS.md: generated per-package test matrix.
- README install section rewritten per package format with checksum
  and attestation verification instructions.
- docs/SAFETY.md privilege section updated for the helper-write split.
- docs/TESTING.md documents the per-package test layer.

### Added (continued from the previous unreleased section)

- `cargo xtask e2e`: an end-to-end suite that runs the real binary inside
  QEMU guests (host kernel + initramfs) against virtual USB/NVMe/virtio
  disks, checks partition tables against golden files, filesystem
  integrity, file hashes and BIOS/UEFI/Secure Boot handoff, and emits
  JSON/Markdown/JUnit reports. See docs/TESTING.md.
- `write --target-file`: attach a regular file to a loop device for the
  duration of a write, for automation and testing.
- Hardware-test-report issue template, JSON schema and converter
  (`scripts/hardware-report.py`) feeding docs/TEST-RESULTS.md.

### Fixed

- BIOS GRUB2 installs failed with "core.img length is not
  sector-aligned" whenever the image (or the bundled asset) shipped an
  unpadded core.img; the file is now zero-padded to the sector boundary
  on the target volume.
- ISO writes with NTFS/exFAT and BIOS boot enabled ran the whole
  partition/format/copy pipeline and then failed at the boot stage;
  the combination is now refused before the disk is touched (these
  targets boot through UEFI:NTFS only).
- The GUI kept running with no visible window when its window was
  destroyed externally (window-manager teardown, `xdotool
  windowclose` under bare Xvfb): `WindowEvent::Destroyed` now goes
  through the same exit path as the close button instead of being
  ignored.
- AppImage packages used an xz-compressed squashfs that the
  type2-runtime's built-in extractor cannot read (zlib/zstd only), so
  the image failed to start; they are now built with zstd.
- The Arch PKGBUILD declared a `libx11-xcb` dependency that does not
  exist on Arch (libX11-xcb.so.1 ships inside `libx11`), making the
  package uninstallable; the dep is removed.
- RPM `Requires` listed twelve X11 libraries by distro package name.
  That broke three ways: openSUSE Tumbleweed/Leap renamed the packages
  (`libX11` → `libX11-6`, …) making deps unresolvable; yum on CentOS 7
  resolved the unqualified sonames to 32-bit multilib libraries the
  x86_64 binary cannot use; and no package in the Fedora aarch64 repos
  provides `libxkbcommon`, making the package uninstallable there.
  The rpm now requires the ten libraries winit dlopens for its X11
  backend plus the two the binary links (`libX11.so.6`,
  `libX11-xcb.so.1`, `libxcb.so.1`, `libXcursor.so.1`, `libXi.so.6`,
  `libXrandr.so.2`, `libXrender.so.1`, `libXext.so.6`,
  `libXxf86vm.so.1`, `libXinerama.so.1`) as sonames with a `(64bit)`
  ISA qualifier on 64-bit builds; `libxkbcommon{,-x11}` moved to
  `Recommends` so the package stays installable where they are absent
  (transitive deps are resolved by rpm itself).
- The GUI found no usable font on openSUSE: `dejavu-fonts` and
  `liberation-fonts` install `DejaVuSans.ttf`/`LiberationSans-*.ttf`
  directly under `/usr/share/fonts/truetype/` (CamelCase, no family
  subdirectory), a layout the font search did not cover. Those paths
  are now probed, so the GUI starts on openSUSE/Tumbleweed/Leap.

### Changed

- The GUI no longer relaunches itself through `pkexec`: the interface
  always runs unprivileged, and START spawns a short-lived hidden
  `helper-write` subcommand through `pkexec` so only the write process is
  elevated. The helper takes a JSON request on stdin, streams JSON
  progress on stdout, and accepts cancellation as a stdin line — the
  polkit prompt now appears at START instead of at launch.

### Tests

- Package-test harness fixes found by the first full release run:
  `source=release` jobs now read the run's `release-assets` artifact
  (the exact files uploaded to the draft) because `gh release download`
  cannot read draft releases; upgrade baselines query the package
  database instead of executing the previous release's binary (v0.2.0
  binaries need a newer glibc than some test distros provide); i686
  jobs moved to `i386/debian:12` (`i386/ubuntu:22.04` has no manifest);
  zypper invocations use the global `--non-interactive` flag;
  tar.gz/rpm-on-apt/AppImage test environments install the X11 client
  libs the binary links against; the aarch64 AppImage is verified by
  extracting its squashfs payload manually because qemu-user cannot
  execute the static-PIE AppImage runtime; rpm-on-apt installs use
  `rpm -U --nodeps` (rpm's dep check cannot see apt-installed libraries —
  `libs-resolve` verifies real linkage — and `-U` replaces files on
  upgrade instead of conflicting); the CentOS 7 job repoints the EOL
  mirror.centos.org repos at vault.centos.org; zypper package removal
  uses `--non-interactive` (`--no-confirm` is not a valid zypper flag
  and the uninstall silently did nothing); the QEMU pkexec job builds
  its cloud-init seed ISO with genisoimage (cloud-localds rejects extra
  payload files), boots with `-machine accel=kvm:tcg` because /dev/kvm
  can exist yet be inaccessible on the runner, gives the virtual USB
  disk 128 MiB (FAT32 needs >= ~33 MiB after partitioning — the helper
  correctly refused a 32 MiB target), and excludes the root-owned
  `lost+found` directory from the uploaded report artifacts.

## [0.2.0] - 2026-12-09

### Added

- Partitioned write modes (Disk or ISO image, MBR/GPT) now work on 4Kn
  devices: all partition and layout math runs in the device's logical
  sector size (512 or 4096) so MBR/GPT LBAs match the byte offsets the
  kernel and formatter actually use, and GPT entry arrays occupy fewer
  sectors on 4Kn. BIOS boot stays 512-only, so 4Kn writes are UEFI-only.
- Windows To Go parses the source ISO once through the whole boot path
  instead of three times (write, edition description, BCD lookup).
- Interface glyphs are drawn from a real SVG icon set rasterized through
  resvg: toolbar buttons, the image-hash availability badge, the
  combo-box chevron, the checkbox check mark and the Windows User
  Experience "?" badge are now anti-aliased vector icons instead of
  hand-assembled rects and font-drawn marks.
- The main window and taskbar show the packaged app icon (the 64x64 PNG
  shipped in the packages, decoded once at startup).
- The image-hashes dialog fields are click targets: clicking a field
  copies its digest to the clipboard.
- Interrupted ISO downloads resume: the body streams into a `.part`
  file while the SHA-256 is computed in the same pass, a cancelled or
  failed attempt keeps the partial file, and the next run verifies the
  bytes already on disk and continues with an HTTP Range request
  (`--continue-at`). The completed, digest-checked download is then
  renamed to its final name.
- Combo boxes are fully keyboard-operable: ArrowUp/ArrowDown walk the
  rows (with auto-scroll and the keyboard highlight winning over mouse
  hover), Enter/Space picks, Tab/Shift+Tab move between controls, and
  unavailable controls are skipped.
- Right-to-left locales (ar-SA, fa-IR, he-IL) now mirror the whole
  dialog layout, matching Win32's WS_EX_LAYOUTRTL behaviour: primitives
  flip, text anchors right, and mouse coordinates are mirrored against
  the logical width so hit-testing is unchanged.
- `scripts/check-docs.sh`: documentation consistency checker wired into
  CI.

### Changed

- Project documentation rewritten and reorganized into `docs/01`–`11`
  with Mermaid architecture diagrams; README slimmed down
  accordingly.
- GUI text that does not fit its box is ellipsized instead of clipped at
  the frame edge (device names, dropdown rows, version-selection rows,
  file-browser rows, volume label).
- Dialog text word-wraps to its measured width: destroy confirmation,
  hash dialog digests (full SHA-256 now visible), Windows User
  Experience labels, version-selection prompt, and settings hints no
  longer overflow their panels in wide locales.
- Dialog rendering runs in logical pixels and upscales to the physical
  surface, fixing half-size fonts and misaligned clicks on HiDPI
  (scale factor != 1) displays.
- The log panel records progress lines only on phase changes and 5%
  buckets instead of one line per chunk, uses a ring buffer for the
  1000-line cap, and clips rows to the panel — a bad-blocks pass no
  longer floods the log or paints over the buttons.
- nix 0.26 → 0.32 and dirs 5 → 7; serde_json bumped to 1.0.157 to pick
  up fixes for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (serde pinned to
  1.0.228 because 1.0.229 was yanked upstream); 35 crates updated within
  declared ranges.
- deb/rpm packages now recommend the DejaVu/Liberation UI fonts so a
  fresh install does not need a manual font step.
- cargo-deny license allow-list extended with BSD-2-Clause (pulled in by
  tiny-skia/usvg/resvg via arrayref).
- Tree is clippy-clean and rustfmt-formatted.

### Fixed

- Closing the window (CLOSE or the X button) during a write no longer
  kills the process mid-write: the first press acts like STOP, and the
  app exits once the worker confirms cancellation.
- Windows To Go no longer hangs at 0%: `wimlib-imagex apply` progress
  pipes are drained in background threads (an unread full pipe blocked
  the child forever), and the child's latest percentage now feeds the
  progress bar; wimlib's stderr tail is included in failure messages.
- File-picker cancel is now distinguished from a missing picker:
  cancelling zenity/kdialog/yad no longer falls through to the next
  picker or the built-in browser, and cancelling the save-log dialog is
  silent instead of logging an error.
- Combo boxes drawn greyed while a write/download runs now actually
  ignore clicks, so selections can no longer change under an in-flight
  operation or orphan a running download.
- Esc closes the built-in file browser like the other modal dialogs.
- Missing fonts fail fast with an error naming the packages to install
  instead of opening a blank window; the About dialog links this
  project's repository instead of upstream Rufus's.
- Fallback fonts load lazily on first missing glyph instead of eagerly
  parsing up to 24 fonts (including ~19MB CJK faces) at startup.
- Text layout (font fallback, kerning, OpenType shaping, bidi
  reordering) is memoized across frames and glyph rasterization is
  cached in a coverage atlas, making redraws dramatically cheaper.
- Bad-blocks pattern fill uses a period-aligned template instead of a
  byte-by-byte rotation over the whole 32MiB chunk.
- The curl availability check is memoized instead of spawning
  `curl --version` before every HTTP request.

## [0.1.1] - 2026-11-27

### Added

- README: independence/name note, Requirements and FAQ/Troubleshooting
  sections, project-status paragraph, and a verification caveat for
  third-party tool comparisons.
- Community and maintenance files: `CONTRIBUTING.md`, `SECURITY.md`, GitHub
  issue templates, pull request template, Dependabot configuration, and
  `ASSETS.md` documenting bundled third-party assets.
- CI: cargo build cache (`Swatinem/rust-cache`), a non-blocking `cargo audit`
  job, and a `cargo deny` license check with an allow-list of the licenses
  present in the tree.

### Changed

- Release binaries are stripped and built with thin LTO
  (`[profile.release]` `strip = true`, `lto = "thin"`), shrinking the binary
  by about 25%.
- The tree is rustfmt-formatted and `cargo fmt --check` is enforced in CI;
  the formatting commit is excluded from `git blame`.
- sha1, sha2 and md-5 upgraded to the digest 0.11 series: the image-hash
  dialog now hex-encodes digest output explicitly and the copy-verify path
  hashes with an explicit read loop (digest 0.11 hashers no longer
  implement `std::io::Write`). Digest results are unchanged — the
  known-vector tests still pass.

None of the entries above changes observable runtime behavior: packaging
size, source formatting, developer docs and CI are the only visible changes,
and the digest upgrade produces byte-identical hash results (verified by the
known-vector tests).

### Fixed

- The HDIO_GETGEO ioctl buffer (`HdGeometry` in `disk.rs`) was smaller than
  the kernel's `struct hd_geometry` on 64-bit Linux, so a successful ioctl
  wrote 4 bytes past the buffer; the Rust mirror now matches the kernel
  layout (16 bytes on LP64), verified by a layout test.

## [0.1.0] - 2026-11-22

Initial public release.

### Added

- Rufus-compatible bootable USB creator for Linux, written in Rust with a
  self-contained `winit` + `softbuffer` GUI (no GTK, Qt, or Electron).
- Write modes: Disk or ISO image (MBR/GPT, FAT32, file-copied install with
  automatic `wimlib-imagex` split for `install.wim` > 4 GiB), raw/DD image
  (including gzip-compressed images), non-bootable, FreeDOS, and Windows To
  Go with Rufus's GPT/MBR boot layouts and BCD stores.
- Windows User Experience dialog: TPM/Secure Boot/RAM check bypasses,
  online-account bypass, local account, and `unattend.xml` customization.
- Official ISO downloads for Windows 11/10 and eight Linux distributions,
  with SHA-256 verification.
- 38-language UI with OpenType shaping and bidi reordering.
- Rufus extras: Rufus MBR with BIOS ID masquerade, old-BIOS fixes,
  UEFI:NTFS bootloader, bad-blocks check, casper-rw persistence, extended
  label/icon files, image hashes, hidden settings dialog, and inline log.
- Safety features: write confirmation, system-disk refusal (`--force`
  override), mid-write STOP, and optional per-file SHA-256 verify.
- Native FAT32 formatter, in-process MBR/GPT writers, ISO9660 parser
  (Rock Ridge + El Torito), and native syslinux/GRUB2 boot patching.
- USB, NVMe, and MMC/SD device detection via sysfs.
- CI builds, lints, and tests on every push; release workflow produces
  `.tar.gz`, `.deb`, and `.rpm` packages for x86_64, i686, ARMv7, and ARM64.
- 128 unit tests; zero clippy warnings.
