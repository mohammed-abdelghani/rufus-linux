# Third-party assets and their provenance

This file documents every file bundled under [`assets/`](assets/). Sources and
licenses are stated only where they can be proven from this repository
(source-code comments, the README Acknowledgements table, or file contents).
Anything not provable is marked **provenance not documented** and listed as a
TODO for the maintainer — no license has been guessed.

## Boot code and loaders

| File | What it is | Source | License |
|---|---|---|---|
| `mbr.bin` | Rufus bootable MBR (assembled from Rufus `res/mbr/mbr.S`) | Rufus project | GPL-3.0 |
| `mbr_win7.bin` | Windows 7 MBR boot record — ms-sys `mbr_win7_0x0`, first 440 bytes | ms-sys (bundled via Rufus; per `src/engine.rs` comment) | GPL-3.0 (ms-sys boot records per README Acknowledgements) |
| `msboot/br_ntfs_0x0.bin` | NTFS partition boot record fragment (offset 0x0) | ms-sys NTFS PBR, "GPL, from the Rufus project" (per `src/engine.rs` comment) | GPL |
| `msboot/br_ntfs_0x54.bin` | NTFS partition boot record fragment (offset 0x54) | ms-sys NTFS PBR, "GPL, from the Rufus project" (per `src/engine.rs` comment) | GPL |
| `freedos/br_fat32_0x0.bin` | FreeDOS FAT32 boot record fragment (offset 0x0) | ms-sys DOS/FreeDOS boot record (per `src/engine.rs` comment) | GPL |
| `freedos/br_fat32_0x52.bin` | FreeDOS FAT32 boot record fragment (offset 0x52) | ms-sys DOS/FreeDOS boot record (per `src/engine.rs` comment) | GPL |
| `freedos/br_fat32fd_0x3f0.bin` | FreeDOS FAT32 boot record fragment (offset 0x3F0) | ms-sys DOS/FreeDOS boot record (per `src/engine.rs` comment) | GPL |
| `freedos/KERNEL.SYS` | FreeDOS kernel | FreeDOS project | GPL-3.0 |
| `freedos/COMMAND.COM` | FreeDOS command interpreter | FreeDOS project | GPL-3.0 |
| `ldlinux_v4.bss` | SYSLINUX 4.07 VBR template | Syslinux project | GPL-2.0-or-later (compatible with GPL-3.0-only) |
| `ldlinux_v4.sys` | SYSLINUX 4.07 loader core | Syslinux project | GPL-2.0-or-later (compatible with GPL-3.0-only) |
| `ldlinux_v6.bss` | SYSLINUX 6.04 VBR template | Syslinux project | GPL-2.0-or-later (compatible with GPL-3.0-only) |
| `ldlinux_v6.sys` | SYSLINUX 6.04 loader core | Syslinux project | GPL-2.0-or-later (compatible with GPL-3.0-only) |
| `boot.img` | GRUB2 boot image | GRUB2 project | GPL-3.0 |
| `core.img` | GRUB2 core image | GRUB2 project | GPL-3.0 |
| `uefi-ntfs.img` | UEFI:NTFS FAT12 boot image (1 MiB, label `RUFUS_BOOT`), written to a trailing partition for NTFS/exFAT targets (`sha256: 72683fa1250eeea772d3399277b434d4e55ba8dd0dc926e52d817e701fc2eb9e`) | `pbatard/uefi-ntfs` (bundled via Rufus) | GPL-2.0-or-later (compatible with GPL-3.0-only) |

## Application assets

| File | What it is | Source | License |
|---|---|---|---|
| `autorun.ico` | Windows icon (5 images, 64x64/48x48 32-bit, `sha256: 15337501f2b2be6b84ecf5571d6419b9a2e54a6c1fcaebf77cbf5becd2ed86e2`) written next to `autorun.inf` by "Create extended label and icon files" (`ExtractAppIcon` parity) | Rufus project (imported in initial commit `165d8de`) | GPL-3.0 |
| `screenshot-main.png` | Screenshot of the rufus-linux main window, used in the README | This project | Project asset — not separately licensed |

## Notes

- Syslinux upstream source headers and `COPYING` specify GPL version 2 "or any later version" (`GPL-2.0-or-later`), which is compatible with redistribution under this project's `GPL-3.0-only` license.
- `mboot.c32` was previously present in `assets/` but unreferenced anywhere in the source tree, tests, or scripts, and has been removed.
- `uefi-ntfs.img` originates from the upstream `pbatard/uefi-ntfs` project (`GPL-2.0-or-later`), compatible with `GPL-3.0-only`.
- `autorun.ico` has been present since the initial commit (`165d8de`) for Rufus `ExtractAppIcon` parity; its SHA-256 and embedded icon metadata are recorded above. The exact upstream Rufus release tag it was extracted from is not recorded in git history.
- `packaging/` contains only project-authored files (desktop entry, AppStream
  metainfo, icon) under the project license — no third-party assets.
