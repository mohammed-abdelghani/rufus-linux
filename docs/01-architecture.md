# Architecture

rufus-linux is a single Rust binary that combines a command-line interface, a self-contained graphical interface, and a write engine for bootable USB media. The code is organized as modules inside one crate; there is no workspace, daemon, or network service.

## Process model

```mermaid
flowchart TD
    subgraph Frontends["Frontends"]
        CLI["CLI<br/>src/main.rs"]
        GUI["GUI<br/>src/gui/mod.rs"]
    end

    subgraph Core["Write engine"]
        ENGINE["src/engine.rs<br/>partition, format, mount, copy, boot, verify"]
        DISK["src/disk.rs<br/>positioned block I/O"]
    end

    subgraph Formats["Format parsers"]
        MBR["src/mbr.rs"]
        GPT["src/gpt.rs"]
        FAT32["src/fat32.rs"]
        ISO["src/iso9660.rs"]
    end

    subgraph Boot["Boot and Windows support"]
        PATCH["src/bootpatch.rs"]
        BCD["src/bcd.rs"]
    end

    subgraph Services["Device, download, settings, locale"]
        DEVICE["src/device.rs"]
        DOWNLOAD["src/download.rs"]
        CONFIG["src/config.rs"]
        LOCALE["src/locale/"]
    end

    CLI -->|"Options"| ENGINE
    GUI -->|"worker thread"| ENGINE
    ENGINE --> DISK
    ENGINE --> MBR
    ENGINE --> GPT
    ENGINE --> FAT32
    ENGINE --> ISO
    ENGINE --> PATCH
    ENGINE --> BCD
    ENGINE --> DEVICE
    ENGINE --> DOWNLOAD
    ENGINE --> CONFIG
    ENGINE --> LOCALE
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
