# Packaging and per-package tests

How release packages are built, which formats exist, and how every
artifact is tested in its own target environment before publish.

## Package formats

| Format | Contents | Architectures | Status |
|---|---|---|---|
| `.tar.gz` | binary + LICENSE + README | x86_64, i686, aarch64, armv7 (glibc >= 2.17); x86_64-musl, i686-musl, aarch64-musl, armv7-musl (static) | supported |
| `.deb` | binary, desktop entry, icon, metainfo, license | amd64, i386, arm64, armhf, riscv64* | supported (*experimental) |
| `.rpm` | same payload as .deb | x86_64, i686, aarch64, armv7hl, riscv64* | supported (*experimental) |
| `.pkg.tar.zst` | same payload as .deb | x86_64 | supported |
| `.apk` | static musl CLI binary | x86_64 | supported (CLI-only) |
| `.AppImage` | glibc GUI binary + type2 runtime | x86_64, aarch64 | supported |

"Supported" means the package passed the per-package test matrix in the
release pipeline — see `docs/PACKAGE-TEST-RESULTS.md` for the generated,
per-run table. Experimental entries are published only if their tests
pass and are labeled experimental in the report.

### Known format limitations

- **musl tarballs and the `.apk` are CLI-only.** The GUI links X11
  through softbuffer -> tiny-xlib -> libX11, which cannot be statically
  linked without forking that stack. The `gui` cargo feature is therefore
  optional: musl builds use `--no-default-features` and ship a fully
  static CLI binary (no dynamic dependencies at all). `rufus-linux gui`
  is not present in these packages; every CLI command works.
- **AppImage privilege elevation**: the GUI spawns `pkexec
  /usr/bin/rufus-linux helper-write`. Inside an AppImage the binary path
  is a FUSE mount under `/tmp/.mount_*`, which polkit/pkexec cannot see —
  the polkit action is registered for the packaged path only. The
  AppImage therefore works for inspection commands but **write
  operations through the GUI require the deb/rpm/tarball install**;
  this is documented in the AppImage's metainfo `launchable` caveat and
  tested for the CLI path only.
- **ppc64le is not shipped.** It was attempted as an experimental
  target, but zig 0.17.1 cannot link its glibc unwind library
  (`__snprintfieee128` undefined in libunwind). Revisit with a newer
  zig or a different linker.
- **Flatpak/Snap are not shipped.** Both sandbox the application away
  from raw block devices (`/dev/sdX`, `/dev/mapper/...`) and from the
  polkit `exec` action the privileged helper needs. A working write tool
  cannot operate inside that sandbox, so shipping one would be a false
  claim. Revisit only if the sandbox story changes (e.g. a privileged
  system helper outside the sandbox).

## How packages are built

All builds happen in `.github/workflows/build.yml` (reusable):

- **glibc targets** use `cargo zigbuild` with the pinned Zig 0.17.1
  toolchain and `GLIBC_FLOOR=2.17`; the `.${GLIBC_FLOOR}` target suffix
  caps the required glibc no matter how new the runner's libc is. The
  build fails if `readelf` shows a higher `GLIBC_*` requirement. The
  `.note.gnu.property` section (x86-64-v3 ISA notes inherited from the
  runner's crt/X11 objects) is stripped so binaries run on pre-v3 CPUs.
- **musl targets** use `cargo zigbuild --no-default-features
  --target <triple>` and the result is verified to be fully static
  (no `INTERP`, no `NEEDED`).
- **`.deb`/`.rpm`** are produced by `fpm` from one staging tree that
  includes `/usr/bin/rufus-linux`, the desktop entry, the hicolor icon,
  the AppStream metainfo and the license. Dependencies are declared per
  family (libc6/glibc floor, libX11 stack; recommends/optdepends for
  wimtools, ntfs-3g, exfatprogs, curl, fonts).
- **`.pkg.tar.zst`** is built by `makepkg` inside an `archlinux`
  container from a prebuilt-binary PKGBUILD generated at build time
  (the source-build PKGBUILD for AUR lives in `packaging/aur/` and is
  not auto-published).
- **`.apk`** is built by `abuild` inside an `alpine:3.21` container and
  ships the static musl binary (`packaging/alpine/APKBUILD` is the
  source-build variant).
- **AppImage** is assembled manually: AppDir + pinned `type2-runtime`
  (SHA-256 verified at fetch time) + `mksquashfs`; no appimagetool.

### Single source of truth for the version

`Cargo.toml` is authoritative. `scripts/check-version.sh` fails if the
PKGBUILD `pkgver`, APKBUILD `pkgver`, or the metainfo `<release>`
disagree, and CI runs it on every PR.

## How per-package tests work

`.github/workflows/package-tests.yml` runs one job per
package x distro x arch. Each job downloads the exact release asset
(or, on PRs, the `dist-*` build artifact), verifies it against
`SHA256SUMS.txt` when in release mode, and runs
`test/package/in-container.sh` inside a privileged container of the
target distro.

In-container checks:

1. Install with the native package manager (`apt install ./x.deb`,
   `dnf`/`rpm -i`, `pacman -U`, `apk add --allow-untrusted`, tarball
   extract, AppImage extract-and-run) from a clean image.
2. File layout: binary under `/usr/bin` (or the package's layout),
   desktop entry, icon, metainfo, license present with sane modes.
3. `rufus-linux --version` matches the release version; `--help`
   works; `ldd` resolves all libraries; musl packages verified static.
4. Functional smoke: `list`, `iso-info` on a pinned ISO fixture, and a
   real non-bootable write to a loop device verified with `fsck.vfat`.
5. GUI smoke under Xvfb for packages that ship the GUI (skipped with a
   stated reason for musl/CLI-only packages).
6. Missing-helper behavior produces a clear error.
7. Uninstall leaves no stray files; deb/rpm upgrades from the previous
   published release are exercised where a previous package exists.

The QEMU system job (`qemu-pkexec`) installs the `.deb` on an Ubuntu
cloud image, authorizes the polkit exec action for the test user, and
runs `pkexec rufus-linux helper-write` as that unprivileged user
against a virtual USB disk — the only test that exercises the real
privilege path. Canary jobs prove the harness fails on a corrupted
package and on a checksum mismatch.

Results are merged by `test/package/merge-report.py` into
`report.json`/`report.md`/`junit.xml` and the generated
`docs/PACKAGE-TEST-RESULTS.md`. Every row carries an environment label:
**Container**, **Emulated (QEMU user-mode)** or **Emulated (QEMU
system)**. None of these is real hardware; real-hardware evidence comes
only from `test/hardware-reports/*.json`.

## Reproducing a single package test locally

```sh
# inside a privileged container of the target distro
docker run --rm --privileged -v "$PWD:/work" -w /work \
  -e PKG_PATH=/work/rufus-linux_0.3.1-5_amd64.deb \
  -e PKG_KIND=deb -e PKG_MGR=apt -e EXPECT_STATIC=0 \
  -e GUI_SMOKE=1 -e WRITE_TEST=1 -e EXPECT_VER=0.3.1 \
  -e RESULT_JSON=/work/result.json \
  -e DISTRO_ID=ubuntu -e ARCH_LABEL=amd64 -e ENV_LABEL=Container \
  -e PKG_NAME=rufus-linux_0.3.1-5_amd64.deb \
  ubuntu:24.04 bash /work/test/package/in-container.sh
```

The full matrix definitions live in `package-tests.yml`; adjust the
image, `PKG_PATH` and flags to match the row you want to reproduce.

## Checksums, signatures and attestations

Every release ships `SHA256SUMS.txt` and `SHA512SUMS.txt` in
`sha256sum -c` format covering all assets. `SHA256SUMS.txt` is also
signed with **cosign keyless** (Sigstore/Fulcio, verified via the
GitHub OIDC identity — no long-lived key exists) producing
`SHA256SUMS.txt.bundle`, and every asset gets a build-provenance
attestation (`actions/attest-build-provenance`).

Verify after download:

```sh
sha256sum -c SHA256SUMS.txt          # or sha512sum -c SHA512SUMS.txt
cosign verify-blob --bundle SHA256SUMS.txt.bundle SHA256SUMS.txt
```

Attestations are viewable on the release's assets in the GitHub UI.

## Reproducibility

- `cargo build --locked` / `cargo zigbuild --locked`: the dependency
  graph is pinned by `Cargo.lock`; the Rust toolchain is pinned by
  `rust-toolchain.toml`.
- Zig is pinned to 0.17.1 by version **and** SHA-256 in the workflows.
- The type2-runtime bytes are pinned by SHA-256.
- `SOURCE_DATE_EPOCH` is set from `git log -1 --format=%ct` during
  packaging: tarballs use sorted names, normalized uid/gid, `--mtime`,
  and `gzip -n`; AppImage squashfs archives use `-mkfs-time` and
  `-all-time`; `fpm` inherits `SOURCE_DATE_EPOCH` from the environment.
  Published bytes are also always the tested bytes (artifacts are
  passed between jobs, never rebuilt), and checksums + attestations
  bind them to this workflow run.
