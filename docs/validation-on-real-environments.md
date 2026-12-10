# Validation on real environments

This document lists checks that require physical or virtual hardware and were not executed during the documentation pass. Run them only on disposable media or disposable virtual machines.

## Block-device write validation

Command template:

```sh
sudo rufus-linux write /dev/sdX /path/to/image.iso --label TEST --verify -y
```

Expected result: partition table, filesystem, copied files, and boot files are created; progress reaches `done`; no error is reported. Confirm the device path with `rufus-linux list` and `rufus-linux disk-info` first.

## Boot validation

After writing an ISO, boot the media on target firmware:

- BIOS/MBR boot for a Linux or Windows ISO.
- UEFI boot for an ISO with `EFI/BOOT/BOOTX64.EFI`.
- UEFI:NTFS boot for NTFS/exFAT Windows media.
- Windows To Go boot on supported hardware.

Expected result: the selected operating system starts or reaches its installer. Record firmware, device model, sector size, and image used.

## Filesystem helper validation

Commands to verify optional helpers:

```sh
command -v mkfs.ntfs
command -v mkfs.exfat
command -v mkfs.ext4
command -v wimlib-imagex
command -v ntfs-3g
command -v chntpw
```

Expected result: each required helper is present for the selected feature. NTFS writes need `mkfs.ntfs`; exFAT writes need `mkfs.exfat`; persistence needs `mkfs.ext4`; Windows To Go and WIM splitting need `wimlib-imagex`; the WUE TPM bypass also needs `chntpw`.

## Download validation

In the GUI, open the download dialog and resolve a Linux distro image. Expected result: the dialog shows the resolved file name and published SHA-256 when available, downloads to the user's download directory, resumes `.part` files after interruption, and rejects digest mismatches.

Microsoft Windows downloads require network access to Microsoft's download endpoints and may depend on region, release, edition, language, and architecture availability.

## GUI validation

Launch the GUI on X11 or a native Wayland session:

```sh
rufus-linux gui
```

Expected result: the main window opens, device list populates, image selection works, START shows the confirmation dialog, STOP cancels a running operation, and settings persist across restarts.

## Sector-size validation

Partitioned write modes support both 512-byte-sector devices and 4Kn (4096-byte logical sector) devices; partition tables, FAT32 geometry, and byte offsets are computed in the device's logical sector size. On 4Kn media BIOS boot is impossible, so only UEFI boot files are installed — verify that the target firmware boots the result. FreeDOS mode remains 512-byte-only (BIOS int13). Raw/DD mode is sector-size agnostic.

## Persistence validation

Write a live Linux ISO with `--persistent <MiB>` on disposable media. Expected result: a `casper-rw` ext4 partition is created when `mkfs.ext4` is available; boot the live system and confirm persistence behavior supported by the ISO.

## Bad-blocks validation

Run `--badblocks` only on disposable media. Expected result: the test writes and reads patterns for the selected pass count, reports bad blocks if found, and aborts after the implemented threshold. All previous data is destroyed.
