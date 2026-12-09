# Architecture

rufus-linux is a single Rust binary that combines a command-line interface, a self-contained graphical interface, and a write engine for bootable USB media. The code is organized as modules inside one crate; there is no workspace, daemon, or network service.

## Process model

```text
+------------------+        +------------------+
| CLI (clap)       |        | GUI (winit/X11)  |
| main.rs          |        | gui/mod.rs       |
+--------+---------+        +--------+---------+
         |                           |
         | parsed Options            | worker thread
         v                           v
+--------------------------------------------------+
| Engine (engine.rs)                               |
| device checks -> partition table -> filesystem   |
| -> mount -> copy/format -> boot files -> verify  |
+--------------------------------------------------+
| Block I/O (disk.rs) and format parsers           |
| mbr.rs gpt.rs fat32.rs iso9660.rs bootpatch.rs   |
| bcd.rs device.rs download.rs config.rs locale/   |
+--------------------------------------------------+
```

The GUI runs long operations on a worker thread and receives progress through a channel. The CLI runs the same `Engine::write_iso` path synchronously and prints progress lines. Both paths share the same destructive-operation checks.

## Main modules

| Module | Responsibility |
|---|---|
| `main.rs` | clap command definitions, CLI parsing, confirmation request, progress printing |
| `engine.rs` | write pipelines, partition layout, filesystem preparation, boot installation, bad-blocks test, Windows To Go |
| `device.rs` | sysfs block-device enumeration and system-root mount detection |
| `disk.rs` | raw block-device access, partition reread, table inspection helpers |
| `mbr.rs`, `gpt.rs` | partition-table parsing and construction |
| `fat32.rs` | native FAT32 formatter and BPB generation |
| `iso9660.rs` | ISO9660 parser, directory records, Rock Ridge names, El Torito catalog, file extraction |
| `bootpatch.rs` | GRUB2 and syslinux boot-code patching |
| `bcd.rs` | Windows Boot Configuration Data store generation/patching for Windows To Go |
| `download.rs` | official ISO download catalog and curl-based transfer engine |
| `config.rs` | JSON settings and session log persistence |
| `locale/` | generated language tables and lookup helpers |
| `gui/` | window, widgets, dialogs, download dialog, icons, rendering |

## Write pipeline

For an ISO write, the engine follows this order:

1. Refuse the device if it hosts the running root filesystem unless the override is set.
2. Parse the image kind: ISO contents mode for ISO images, raw byte mode for other images.
3. Open the target device and compute the partition layout.
4. Write MBR or GPT, including optional persistence, UEFI:NTFS, and old-BIOS compatibility partitions.
5. Format the main filesystem: FAT32 natively, NTFS/exFAT through external helpers.
6. Mount the partition, copy ISO files, split oversized WIM files when required, and write boot files.
7. Optionally verify copied files and unmount.

Raw mode skips partitioning and formatting and writes the image bytes directly. Non-bootable mode formats only. FreeDOS and Windows To Go use dedicated pipelines.

## Safety boundaries

The engine treats every write as destructive. It checks for the system-root mount before opening the write path, supports cooperative cancellation, and verifies copied files only when requested. Optional bad-blocks testing is a separate destructive pattern-write stage.

## External boundaries

The project intentionally keeps the GUI dependency set small (`winit`, `softbuffer`, `ab_glyph`, `resvg`, `rustybuzz`, `unicode-bidi`). It calls external commands only for filesystem helpers and downloads: `mkfs.ntfs`, `mkfs.exfat`, `mkfs.ext4`, `wimlib-imagex`, `ntfs-3g`, `chntpw`, `curl`, and desktop file pickers. Missing helpers are reported as errors or warnings at the point they are needed.
