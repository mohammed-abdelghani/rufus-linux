# CLI reference

The binary is `rufus-linux`. Running it without a subcommand launches the GUI.

## `rufus-linux list [--all]`

Lists block devices found through sysfs. Without `--all`, the list contains USB/removable candidates. With `--all`, fixed internal drives are included while virtual devices remain excluded.

Output columns are device path, human-readable size, model, vendor, bus, removable flag, and serial when present.

## `rufus-linux write <DEVICE> [IMAGE] [OPTIONS]`

Runs the destructive write pipeline. Unless `-y/--yes` is supplied, the command prints the target, size, model, image description, persistence size when applicable, bad-blocks warning when applicable, and the removable-media Windows To Go warning when applicable, then asks for confirmation.

Progress lines use the form `[phase] message done/total`.

### Options

See [Configuration reference](06-configuration-reference.md#cli-options) for the complete option table. Key constraints:

- `--fs` accepts `fat32`, `ntfs`, or `exfat`.
- `--mode` accepts `auto`, `disk-image`, `non-bootable`, `freedos`.
- `--image-option wtg` requires disk-image mode and NTFS.
- `--badblocks` accepts only `0` through `4`.
- `--disk-id` accepts hexadecimal `0x80` through `0x87`.
- `--persistent` accepts an optional MiB value; omitted value means 512 MiB.
- `--force` overrides the system-root refusal.

## `rufus-linux iso-info <ISO>`

Prints ISO9660 metadata:

- volume ID
- logical block size
- path-table LBA
- entry count
- El Torito boot catalog LBA and boot image records
- up to 30 file entries with sizes and paths

## `rufus-linux disk-info <PATH>`

Opens an image or device read-only and prints the partition table. Output is labeled `Partition table: MBR`, `Partition table: GPT`, or `No partition table found.`

## `rufus-linux gui [--locale CODE]`

Launches the graphical interface. `--locale` accepts a Rufus locale code such as `ar-SA`, `fr-FR`, or `zh-CN`; invalid codes produce an error listing valid codes. With no subcommand, `rufus-linux` behaves as `rufus-linux gui`.

## `rufus-linux fmt-file <FILE> <SIZE_MB>`

Debug helper that creates or truncates a file to the requested MiB size and formats it as FAT32 with label `TEST`.

## `rufus-linux bcd-gen <OUT> [OPTIONS]`

Debug helper that writes a BCD store for QEMU boot testing. Options select GPT or MBR device references, disk/partition GUIDs or signature/offset, and optional kernel-debug chain.

## Exit behavior

Successful commands return `0`. Errors are reported through anyhow diagnostics and return a non-zero status. A user abort during the confirmation request or a cancelled write returns an error rather than a partial success message.
