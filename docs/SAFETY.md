# Safety and trust

Writing to a block device destroys everything on it. rufus-linux is an
early-stage project (v0.x). Double-check the selected device every time,
use disposable media, and keep backups. This page lists only guarantees
that are backed by an automated test or CI check; each entry names the
e2e scenario that proves it. Emulated results come from QEMU guests —
see [Testing](TESTING.md) for what that does and does not cover.

## Verified guarantees

| Guarantee | Evidence |
|---|---|
| Refuses to write the device hosting the root filesystem unless `--force` is given | e2e `safety-rootfs-refusal` (refusal) and `safety-rootfs-force` (override) |
| Asks for confirmation before every write; declining aborts before any write | e2e `safety-confirm-decline`; `--yes`/`-y` is the explicit opt-out used throughout the suite |
| Refuses a target that is too small for the image, with a clean error | e2e `safety-too-small` |
| Refuses NTFS/exFAT targets in BIOS mode before wiping the disk (these boot only via UEFI:NTFS) | e2e `safety-ntfs-bios-refused` |
| `--verify` detects content mismatches between source image and written files | e2e `feat-verify`; unit tests in `src/engine.rs` |
| ISO downloads are SHA-256 verified; a checksum mismatch aborts the write | `src/download.rs` checksum tests; e2e download-fixture scenarios |
| Corrupt or truncated images fail with a clean error, no crash and no partial success reported | e2e `failure-corrupt-iso` |
| Missing optional helpers (`mkfs.ntfs`, `wimlib-imagex`, ...) produce a clear error instead of a crash | e2e `failure-missing-mkfs-ntfs` |
| Cooperative cancel (STOP) aborts the write mid-operation | engine `check_cancel` calls in `src/engine.rs`; e2e cancel scenarios |
| 4Kn-sector devices are refused for partitioned modes; raw/DD writes still work | e2e `device-virtio4k-refusal`, `raw-virtio4k-ok` |
| The harness itself cannot touch host disks: the e2e runner only accepts guest-created virtual devices | `test/xtask/src/safety.rs` unit tests |

## Privilege model

The GUI always runs unprivileged. When the user presses START it spawns a
short-lived hidden `rufus-linux helper-write` subprocess through `pkexec`;
polkit authorizes the `org.freedesktop.policykit.exec` action and only the
write process — which performs the partition/format/copy work — runs as
root for the duration of the write (see `src/gui/` and `src/main.rs`).
The helper speaks a JSON-lines protocol on stdin/stdout and accepts a
cancel line on stdin. The GUI process itself never holds root.

## Not yet verified

These behaviors exist in the code but have no automated proof yet; they
are listed here instead of being claimed:

- bad-blocks testing on real marginal media (only emulated patterns run)
- behavior on cheap or counterfeit flash controllers
- genuine vintage BIOS handling of the 0xEA partition type and disk-ID
  masquerade (emulated SeaBIOS only)
- Windows To Go booting Windows itself (write pipeline is tested with a
  synthetic WIM; real Windows boot is manual/hardware-only)
- Secure Boot *acceptance* of signed media (the suite verifies rejection
  of unsigned media under OVMF Secure Boot)

## Reporting

Suspect a safety bug? See [Security Policy](../SECURITY.md) for private
vulnerability reporting. Test results, including failures and skips, are
published in [Test results](TEST-RESULTS.md).
