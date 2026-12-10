# Glossary

| Term | Meaning |
|---|---|
| BIOS | Basic Input/Output System; legacy boot path used by MBR boot code. |
| BCD | Boot Configuration Data; Windows boot configuration store used by Windows To Go. |
| casper-rw | label/name used for the Linux persistence partition created with `--persistent`. |
| DD | direct byte-for-byte copy of an image to a device. |
| El Torito | ISO9660 boot catalog mechanism for bootable CDs/ISOs. |
| ESP | EFI System Partition; FAT32 partition used by UEFI boot. |
| FAT32 | file allocation table filesystem implemented natively by the project. |
| FreeDOS | DOS-compatible system written to bootable FAT32 media by FreeDOS mode. |
| GPT | GUID Partition Table; modern partition-table format selected with `--gpt`. |
| GRUB2 | Grand Unified Bootloader version 2; BIOS boot files patched by the engine. |
| ISO9660 | optical-disc filesystem format parsed by `iso-info` and ISO write mode. |
| MBR | Master Boot Record; legacy partition-table format used by default. |
| MSR | Microsoft Reserved Partition; created before the main partition for Windows To Go on GPT. |
| NTFS | Windows filesystem; formatted through `mkfs.ntfs`. |
| exFAT | extended FAT filesystem; formatted through `mkfs.exfat`. |
| persistence partition | extra partition for live Linux session persistence. |
| Rock Ridge | ISO9660 extension preserving Unix filenames and metadata. |
| Rufus MBR | bundled Rufus-compatible MBR boot code used by default for BIOS writes. |
| syslinux | Linux bootloader family; loader files are patched for BIOS bootable media. |
| UEFI | Unified Extensible Firmware Interface; modern boot path. |
| UEFI:NTFS | trailing partition image that lets UEFI firmware read NTFS/exFAT volumes. |
| WIM | Windows Imaging Format; Windows installation image processed by `wimlib-imagex`. |
| Windows To Go | Windows feature for running Windows from external media; implemented as a dedicated write mode. |
| WUE | Windows User Experience; optional unattend.xml customizations for Windows installs. |
| XWayland | X11 compatibility layer used as a fallback when the GUI runs on Wayland sessions without a Wayland display. |
