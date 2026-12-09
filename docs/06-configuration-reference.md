# Configuration reference

## Environment variables

| Variable | Meaning | Default |
|---|---|---|
| `RUST_LOG` | tracing filter for diagnostic logs | `info` |
| `RUFUS_LINUX_NOROOT` | when set, prevents the GUI from relaunching through `pkexec`; intended for debugging | unset |
| `HOME` | used for settings/log paths, GUI relaunch environment, and download defaults | system value |
| `XDG_CONFIG_HOME` | controls the config directory through `dirs::config_dir()` | platform default |
| `LANG`, `LC_ALL`, `LC_MESSAGES` | used for GUI language detection when no locale is saved or forced | system locale |
| `USER` | used for Windows User Experience unattend defaults | system user |

## CLI options

### `write`

| Option | Type/default | Meaning and validation |
|---|---|---|
| `<DEVICE>` | required | target block device or image file path accepted by `Disk::open` |
| `[IMAGE]` | optional | image file; required for `--mode disk-image` and Windows To Go |
| `--label <LABEL>` | `RUFUS` | volume label; FAT labels are sanitized to 11 bytes |
| `--gpt` | off | use GPT instead of MBR |
| `--quick` | on | quick format; there is no disable flag in the CLI |
| `--fs <FS>` | `fat32` | `fat32`, `ntfs`, or `exfat` |
| `--badblocks <0-4>` | disabled | destructive bad-blocks selector: 0=1 pass, 1=2 passes, 2=SLC, 3=MLC, 4=TLC |
| `--efi-only` | off | skip BIOS boot installation |
| `--verify` | off | verify copied files with SHA-256 |
| `--persistent [<MIB>]` | disabled; missing value `512` | create a `casper-rw` persistence partition |
| `--old-bios-fixes` | off | add BIOS compatibility partition and track-align MBR layout |
| `--no-rufus-mbr` | off | use the Windows 7 MBR instead of the Rufus MBR |
| `--disk-id <ID>` | `0x80` | BIOS disk-ID masquerade; accepted range `0x80`-`0x87` |
| `--no-autorun` | off | skip `autorun.inf` and `autorun.ico` |
| `-y`, `--yes` | off | skip the y/N confirmation request |
| `--force` | off | allow overwriting a device that hosts the root filesystem |
| `--mode <MODE>` | `auto` | `auto`, `disk-image`, `non-bootable`, `freedos` |
| `--image-option <IMAGE_OPTION>` | `standard` | `standard` or `wtg` for Windows ISOs |
| `--wim-index <WIM_INDEX>` | `1` | 1-based Windows To Go WIM edition index; values are clamped to at least 1 |

`--image-option wtg` requires `--mode disk-image` and `--fs ntfs`.

### Other commands

| Command | Options |
|---|---|
| `list` | `--all` includes fixed/internal drives |
| `gui` | `--locale CODE` forces a UI locale |
| `iso-info` | positional ISO path |
| `disk-info` | positional image/device path |
| `fmt-file` | positional file path and size in MiB |
| `bcd-gen` | output path plus GPT/MBR device-reference and kernel-debug options |

## GUI settings file

Settings are stored as JSON at `~/.config/rufus-linux/settings.json` on systems where `dirs::config_dir()` resolves to `~/.config`.

| Field | Type/default | Meaning |
|---|---|---|
| `image_path` | string, empty | last selected image |
| `label` | string, `RUFUS` | volume label |
| `fs` | string, `fat32` | `fat32`, `ntfs`, or `exfat` |
| `image_option` | integer, `0` | `0` standard, `1` Windows To Go |
| `gpt` | bool, `false` | GPT partition scheme |
| `efi_only` | bool, `false` | UEFI-only target |
| `verify` | bool, `false` | verify copied files |
| `quick` | bool, `true` | quick format |
| `badblocks` | bool, `false` | enable bad-blocks test |
| `badblocks_sel` | integer, `0` | bad-blocks pass selector |
| `persist_gb` | integer, `0` | persistence size in GiB for GUI persistence slider |
| `list_usb_hdd` | bool, `true` | include USB hard drives in device list |
| `old_bios_fixes` | bool, `false` | old-BIOS compatibility fixes |
| `advanced_open` | bool, `false` | advanced drive properties section state |
| `recent_images` | array, empty | recent image paths |
| `last_device` | string, empty | last selected device |
| `extra_hashes` | bool, `false` | show SHA-512 in image hashes |
| `use_rufus_mbr` | bool, `true` | use Rufus MBR boot code |
| `large_fat32` | bool, `false` | allow FAT32 above the normal GUI size limit |
| `preserve_timestamps` | bool, `false` | preserve ISO timestamps on copied files |
| `persistent_log` | bool, `false` | append session log across runs |
| `enable_usb_debug` | bool, `false` | verbose USB enumeration logging |
| `locale` | string, empty | saved UI locale code; empty means detect |

Missing fields in older settings files fall back to defaults.

## GUI shortcuts and hidden settings

| Input | Effect |
|---|---|
| Alt-H | extra hashes |
| Alt-A | use Rufus MBR |
| Alt-L | force large FAT32 formatting |
| Alt-T | preserve timestamps |
| Alt-. | USB enumeration debug |
| Ctrl-P | persistent log |
| Ctrl-L | toggle log panel |
| Ctrl-V | paste into focused field |
| Tab / Shift-Tab | move between combos |
| Esc | close dialogs, dropdowns, and overlays |
