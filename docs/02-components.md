# Components

This document lists the main source components and the interfaces they expose inside the crate.

## Command-line front end

`src/main.rs` defines the clap CLI and maps arguments to `engine::Options`. Public commands:

- `list [--all]`: enumerate block devices from sysfs.
- `write <DEVICE> [IMAGE]`: run the write engine after a confirmation request.
- `iso-info <ISO>`: print ISO9660 metadata.
- `disk-info <PATH>`: inspect MBR/GPT read-only.
- `gui [--locale CODE]`: launch the graphical interface.
- `fmt-file <FILE> <SIZE_MB>`: debug FAT32 file formatter.
- `bcd-gen <OUT>`: debug BCD store generator for boot testing.

The CLI converts `--mode`, `--image-option`, `--badblocks`, `--disk-id`, `--persistent`, and `--fs` into engine types. It also performs the destructive-operation confirmation and the removable-media Windows To Go warning.

## Write engine

`src/engine.rs` contains the main pipelines:

- `Engine::write_iso`: entry point for all write modes.
- `write_raw`: byte-for-byte image write with gzip support.
- `write_iso_contents`: partition, format, mount, copy, boot, verify.
- `format_only`: non-bootable formatting.
- `write_freedos`: FreeDOS bootable FAT32 volume.
- `write_windows_to_go`: WIM application and Windows boot files.
- `partition_and_format`: partition table and filesystem preparation.
- `badblocks_test`: destructive pattern write/read verification.
- `install_boot`, `install_grub2`, `install_syslinux`: BIOS/UEFI boot installation.

All partitioned pipelines run their layout math in the device's logical
sector size (512 B on regular media, 4096 B on 4Kn drives; 1024/2048 B are
accepted by the same code paths). MBR/GPT LBAs, the 1 MiB alignment
quantum, CHS track alignment, trailing-partition placement, FAT32
`bytes_per_sector`, and every byte offset scale accordingly. BIOS boot
installers (syslinux, GRUB2 i386-pc, FreeDOS, the NTFS partition boot
record) stay 512-byte-only because BIOS int13 cannot read larger sectors;
on 4Kn media the write completes UEFI-only (FAT32/ESP or the UEFI:NTFS
trailing partition).

Important types:

- `Options`: filesystem, partition scheme, label, verification, persistence, write mode, bad-blocks selector, Rufus MBR/disk ID, autorun, timestamps.
- `WriteMode`: `DiskImage`, `NonBootable`, `FreeDos`, `WindowsToGo`.
- `FsKind`: `Fat32`, `Ntfs`, `Exfat`.
- `PartitionScheme`: `Mbr`, `Gpt`.
- `BadBlocksTest`: disabled, one pass, two passes, SLC/MLC/TLC four-pass sets.
- `Progress`: phase name, byte counters, message.

## Device and disk access

`src/device.rs` enumerates `/sys/block` devices, filters virtual/read-only devices, detects USB/removable transports, and finds system-root mounts. `src/disk.rs` provides positioned reads/writes, partition rereads, and table inspection used by `disk-info`.

## Filesystem and image parsers

- `src/fat32.rs`: computes FAT32 geometry, writes boot sector, FSInfo, FATs, root directory, and optional zeroing.
- `src/iso9660.rs`: parses volume descriptors, directory records, Rock Ridge names, El Torito entries, and extracts files.
- `src/mbr.rs`: parses/builds MBR partition entries.
- `src/gpt.rs`: parses/builds GPT headers and entries with GUID helpers.

## Boot and Windows support

- `src/bootpatch.rs`: pure functions for GRUB2 `boot.img`/`core.img` and syslinux `ldlinux` patching.
- `src/bcd.rs`: builds and patches Windows BCD stores for Windows To Go.
- `src/engine.rs` WIM helpers: locate `install.wim`/`install.esd`/`install.swm`, parse WIM XML metadata for edition names, split oversized WIM files, apply WIM through `wimlib-imagex`.

## GUI

`src/gui/mod.rs` implements the window, widget tree, dropdowns, dialogs, log panel, settings, file browser, image hash display, and worker-thread progress handling. `src/gui/download.rs` implements the download dialog. `src/gui/icons.rs` rasterizes the SVG icon set.

The window runs with client-side decorations (`winit` `with_decorations(false)`): `gui/mod.rs` paints its own 30px caption bar — app icon and title, Windows-style minimize/maximize/close buttons with hover states, drag-to-move through `drag_window()`, and double-click-to-maximize. On Wayland compositors that refuse CSD, `is_decorated()` stays true and the native server-side frame is kept instead (no doubled titlebar). All widget text is vertically centred from real font metrics (`Painter::centered_line`), and RTL locales mirror the whole dialog including the caption strip.

## Downloads

`src/download.rs` contains the Windows and Linux ISO catalog, Microsoft download flow, distro checksum resolution, curl subprocess wrapper, streaming SHA-256 hashing, resume support, and destination selection.

## Settings and localization

`src/config.rs` loads/saves `settings.json` and writes `rufus.log`. `src/locale/` contains the generated language list and per-language tables; English is the source locale and untranslated strings fall back to English. The shipped set is **37 locales** (English plus 36 translations); upstream Rufus `he-IL` is intentionally not shipped. RTL locales are Arabic (`ar-SA`) and Persian (`fa-IR`).
