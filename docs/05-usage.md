# Usage

This guide covers the main user workflows. Commands that write to a device are destructive; use only disposable media and verify the device path before running them.

## Inspect before writing

List candidate devices:

```sh
rufus-linux list
rufus-linux list --all
```

Inspect an image:

```sh
rufus-linux iso-info /path/to/image.iso
```

Inspect a partition table without writing:

```sh
rufus-linux disk-info /dev/sdX
rufus-linux disk-info /path/to/image.img
```

## Prepare a non-bootable drive

```sh
sudo rufus-linux write /dev/sdX --mode non-bootable --label DATA --fs exfat -y
```

This partitions and formats the device without copying an image. `--fs` accepts `fat32`, `ntfs`, or `exfat`; NTFS and exFAT require the corresponding external formatter.

## Write an ISO in contents mode

```sh
sudo rufus-linux write /dev/sdX /path/to/image.iso --label UBUNTU --fs fat32 --verify -y
```

The engine partitions the device, formats the selected filesystem, copies the ISO9660 tree, and installs boot files detected in the image. Use `--gpt` for a GUID Partition Table layout and `--efi-only` to skip BIOS boot installation.

For Windows ISOs, `--fs ntfs` avoids the FAT32 file-size limit for `install.wim`. If a FAT32 target is selected and the WIM exceeds the safe size, the engine attempts to split it with `wimlib-imagex`.

## Write a raw image

```sh
sudo rufus-linux write /dev/sdX /path/to/image.img -y
sudo rufus-linux write /dev/sdX /path/to/image.img.gz -y
```

Raw mode writes bytes directly and does not create a new partition table unless the image contains one. Gzip-compressed `.img.gz` files are decompressed during the write.

## Create a FreeDOS drive

```sh
sudo rufus-linux write /dev/sdX --mode freedos --label FREEDOS -y
```

FreeDOS mode requires FAT32 and writes the bundled FreeDOS boot files and boot record.

## Create a Windows To Go drive

```sh
sudo rufus-linux write /dev/sdX /path/to/windows.iso --fs ntfs --image-option wtg --wim-index 1 -y
```

Windows To Go applies the selected `install.wim` edition to an NTFS volume and writes BIOS/UEFI boot files. It requires `wimlib-imagex` and `mkfs.ntfs`. The CLI warns when the target is removable media because Microsoft does not support Windows To Go on removable drives and boot may fail.

In the GUI, selecting the Windows To Go image option opens the edition picker when needed, followed by the Windows User Experience dialog.

## Add a Linux persistence partition

```sh
sudo rufus-linux write /dev/sdX /path/to/ubuntu.iso --persistent 2048 -y
```

`--persistent` accepts a size in MiB and defaults to 512 MiB when no value is provided. The engine creates a `casper-rw` ext4 partition when `mkfs.ext4` is available.

## Run the bad-blocks test

```sh
sudo rufus-linux write /dev/sdX /path/to/image.iso --badblocks 1 -y
```

`--badblocks` accepts values `0` through `4`: one pass, two passes, or four-pass SLC/MLC/TLC pattern sets. This stage writes test patterns across the whole device before the selected write mode continues; it is destructive and should only be used on disposable media.

## Download an ISO from the GUI

Open the GUI, use the SELECT split button, and choose the download entry. Windows releases are resolved through Microsoft's download flow; Linux distro images are resolved against published checksum data. Downloads stream through `curl`, support resume through `.part` files, and verify SHA-256 when a published digest is available.

## GUI workflow

1. Start `rufus-linux gui` or `rufus-linux`.
2. Select a device from the device combo.
3. Select an image through SELECT, the recent-files menu, or the download dialog.
4. Choose partition scheme, target system, filesystem, and advanced options.
5. Press START and confirm the destructive-operation dialog. The write itself runs in a `helper-write` child elevated through `pkexec`, so the GUI window stays unprivileged; the polkit authorization dialog appears at this point.
6. Use STOP to cancel a running write.

The window has no server-side frame: a custom caption bar provides minimize, maximize/restore, close, drag-to-move, and double-click maximise. On compositors that keep native decorations, the standard frame is used instead.

GUI settings persist in `~/.config/rufus-linux/settings.json`; the session log is written to `~/.config/rufus-linux/rufus.log`.
