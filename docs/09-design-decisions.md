# Design decisions

This document records architectural choices visible in the repository. It describes decisions, not planned work.

## Single Rust crate with a custom GUI

Context: the project needs a Rufus-like desktop workflow on Linux without depending on GTK or Qt.

Decision: implement one Rust crate using `winit` and `softbuffer`, with custom widgets and text shaping.

Impact: the binary has a small GUI dependency set and no C GUI toolkit, but the project owns all widget behavior, rendering, and input handling.

## ISO contents mode by default

Context: Rufus-style USB creation usually means a partitioned filesystem with copied files, not only a raw image write.

Decision: detect ISO images and write them through partition/format/mount/copy/boot pipelines; use raw byte writes for non-ISO images.

Impact: the engine can install boot files and split large WIM files, but it depends on mount helpers and filesystem tools for some targets.

## Native FAT32 formatter

Context: FAT32 is the default filesystem for bootable Linux/Windows sticks and must work without requiring `mkfs.vfat`.

Decision: implement FAT32 geometry, BPB, FSInfo, FAT tables, and root directory writing in `src/fat32.rs`.

Impact: FAT32 writes are self-contained and testable, while NTFS/exFAT still rely on external formatters.

## External helpers for non-FAT32 filesystems and WIM operations

Context: NTFS, exFAT, ext4 persistence, WIM application, and registry patching are complex filesystem formats.

Decision: call `mkfs.ntfs`, `mkfs.exfat`, `mkfs.ext4`, `wimlib-imagex`, `ntfs-3g`, and `chntpw` where needed.

Impact: optional features depend on host packages; failures are localized to the operation that needs the helper.

## Sysfs device enumeration

Context: the GUI and CLI need reliable whole-disk detection on Linux.

Decision: enumerate `/sys/block`, resolve transport through sysfs subsystem links, and filter virtual/read-only devices.

Impact: USB/removable devices are listed by default, fixed disks only with `--all`, and partition node naming handles NVMe/MMC `p` suffixes.

## Rufus-compatible boot assets and layouts

Context: the project aims for workflow and layout compatibility with Rufus.

Decision: bundle documented boot assets under `assets/` and implement MBR/GPT layouts, UEFI:NTFS, FreeDOS, syslinux, GRUB2, Windows To Go, and bad-blocks behavior in Rust.

Impact: provenance is tracked in `ASSETS.md`; users get familiar layouts, but bundled third-party assets carry their own licenses.

## Generated localization tables

Context: the GUI needs many locales with RTL and complex script support.

Decision: generate language tables from upstream Rufus `.po` data and keep English as the fallback source string. The shipped set is 37 locales; upstream `he-IL` is intentionally excluded.

Impact: translations stay aligned with Rufus terminology, but generated files must not be edited manually. Saved `he-IL` settings fall back to English through `lang_index()`.

## Custom caption bar (client-side decorations)

Context: the GUI is a fixed-layout dialog; the stock server-side title bar looked out of place and could not match the widget styling.

Decision: disable window decorations and paint a custom 30px caption bar (icon, title, min/max/close, drag-to-move, double-click maximise). On Wayland, `is_decorated()` detects compositors that refuse CSD and the native frame is kept as a fallback.

Impact: the window chrome matches the UI on X11 and cooperative Wayland compositors; compositors enforcing SSD simply keep their native frame.

## Download engine through `curl`

Context: the download feature needs HTTP downloads, redirects, cookies, resume, and progress without adding an HTTP client dependency.

Decision: shell out to the system `curl` binary and stream output through the process for hashing.

Impact: downloads match the project's subprocess style and support `.part` resume, but require `curl` at runtime.

## Safety through explicit destructive-operation checks

Context: a bootable-media writer can erase the running system if misused.

Decision: check system-root mounts before writes, require confirmation unless bypassed, support cancellation, and keep bad-blocks testing as a separate destructive stage.

Impact: accidental writes to the host system are refused by default; users can still override with `--force` at their own risk.
