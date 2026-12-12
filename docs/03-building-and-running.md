# Building and running

## Requirements

- Linux with X11 or Wayland for the GUI. On Wayland sessions the GUI runs natively when `WAYLAND_DISPLAY` is available and falls back to XWayland otherwise.
- Rust stable toolchain for source builds.
- X11 development libraries for compilation: `libx11-dev` and `libx11-xcb-dev` on Debian/Ubuntu; equivalent X11 development packages on other distributions. No Wayland development libraries are needed — the Wayland backends load `libwayland` at runtime.
- Root privileges or `pkexec` for write operations.
- Optional runtime helpers depending on the selected filesystem or feature: `mkfs.ntfs`, `mkfs.exfat`, `mkfs.ext4`, `wimlib-imagex`, `ntfs-3g`, `chntpw`, `curl`, `zenity`/`kdialog`/`yad`.

Prebuilt release packages target glibc 2.17 or newer and the four Linux architectures built by the release workflow.

## Install from a release package

Release assets are attached to GitHub releases by the release workflow. Package types are `.tar.gz`, `.deb`, and `.rpm` for x86_64, i686, ARMv7, and ARM64 targets, with `SHA256SUMS.txt` covering the assets.

Example commands documented by the repository:

```sh
tar xzf rufus-linux-<tag>-<arch>.tar.gz
sudo ./rufus-linux-<tag>-<arch>/rufus-linux
```

For Debian-family systems, install the `.deb` with the distribution package manager. For RPM-family systems, install the `.rpm` with `dnf`, `zypper`, or `rpm`. Verify checksums from `SHA256SUMS.txt` before installing when practical.

## Build from source

Install the toolchain and X11 development libraries, then build:

```sh
cargo build --locked --release
```

The binary is written to `target/release/rufus-linux`. CI uses the same locked release build.

## Run

List devices:

```sh
rufus-linux list
rufus-linux list --all
```

Launch the GUI:

```sh
rufus-linux gui
rufus-linux gui --locale ar-SA
```

Run CLI help:

```sh
rufus-linux --help
rufus-linux write --help
```

Write operations require root or `pkexec`. The GUI itself runs unprivileged: START spawns a short-lived `helper-write` child through `pkexec`, so only the write process is elevated. `RUFUS_LINUX_NOROOT=1` disables the `pkexec` elevation for debugging; writes will still fail without privileges.

## Verification commands

```sh
cargo fmt --check
cargo clippy -- -D warnings
./test/run unit
cargo deny check licenses
```

These commands were run successfully during the documentation baseline on the repository's stable Rust toolchain.

## Troubleshooting

- **No usable UI font**: install DejaVu and Liberation font packages, then retry.
- **No file picker**: install `zenity`, `kdialog`, or `yad`; otherwise the built-in browser is used.
- **NTFS/exFAT format fails**: install `mkfs.ntfs` or `mkfs.exfat`.
- **Windows To Go or WIM split fails**: install `wimlib-imagex`.
- **Persistence partition unavailable**: install `mkfs.ext4`.
- **Downloads fail**: install `curl` and check network access to Microsoft or distro servers.
- **Device not listed**: use `list --all` for fixed disks; the GUI normally lists USB/removable devices only.
