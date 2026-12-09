# Security model

rufus-linux performs privileged, destructive operations on block devices. This document describes the safety controls implemented in the repository; it is not legal or security certification advice.

## Primary risks

- Writing a partition table, filesystem, or raw image erases existing data.
- Bad-blocks testing writes patterns across the whole device.
- Mounting and copying files can expose the target filesystem to the host.
- External helpers run with the privileges of the rufus-linux process.
- Downloads fetch files from external servers and must be integrity-checked.

## Implemented controls

- **System-root refusal**: before writing, the engine checks `/proc/mounts` for `/`, `/boot`, `/efi`, or `/boot/efi` on the target device or its partitions. The write is refused unless `--force` is supplied.
- **Confirmation request**: the CLI prints the target, size, model, image description, persistence size, bad-blocks warning, and Windows To Go removable-media warning before asking for confirmation. `-y/--yes` bypasses this request.
- **Cooperative cancellation**: GUI writes and downloads use atomic cancel flags checked between steps and inside copy/write loops.
- **Device filtering**: normal enumeration excludes virtual/read-only devices and, outside `--all`, fixed internal drives.
- **Integrity checks**: ISO downloads verify SHA-256 when a published digest exists; `write --verify` compares copied files by hash.
- **Privilege boundary**: raw device access requires root or `pkexec`; the GUI attempts a `pkexec` relaunch and forwards only display/session variables needed to open the window.
- **External command use**: filesystem and WIM helpers are invoked only for the selected mode; missing tools produce errors or warnings at the point of use.

## Operational guidance

- Use only disposable USB media for write tests.
- Verify the device path with `rufus-linux list` and `rufus-linux disk-info` before writing.
- Do not use `--force` unless the device is known not to contain the running system.
- Do not use `--badblocks` on media whose contents must be preserved.
- Review downloaded files against published checksums when available.
- Keep settings and logs private; `settings.json` contains paths and options, and `rufus.log` can contain device details.

## Reporting

Report vulnerabilities privately through GitHub private vulnerability reporting as described in the [Security Policy](../SECURITY.md). Include reproduction steps, version, distro, kernel, and relevant logs without private data.
