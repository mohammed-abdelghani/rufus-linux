# Test suite — `test/`

This directory contains **everything related to testing**: the test
runner, the unit tests (extracted from `src/`), the e2e harness crate,
fixtures, golden files, package-test scripts, and hardware reports. The
product code in `src/` contains no test files.

All test commands are invoked manually through `test/run`; nothing runs
automatically on the local machine. Tests **always execute on GitHub
Actions** — local runs are for debugging only and rarely needed.

## Layout

```
test/
├── run                 dispatcher — single entry point for every suite
├── README.md           this file
├── unit/               unit tests extracted from src/ (compiled via
│                       #[path] attributes; still part of the crate,
│                       so they can test private items)
├── xtask/              e2e harness crate (`cargo xtask` alias)
├── e2e/                scenarios' golden files, fixtures, cache, reports
├── package/            per-package install/upgrade test scripts + reports
└── hardware-reports/   human-submitted real-hardware validation reports
```

## Quick reference

| Command | Goal | Runs where |
|---|---|---|
| `test/run unit` | ALL unit tests of the main crate | CI `ci.yml` + local |
| `test/run unit <filter>` | ONE module/test only (e.g. `test/run unit fat32`) | local (debugging) |
| `test/run unit-xtask` | ALL unit tests of the `xtask` crate | CI `ci.yml` + local |
| `test/run e2e` | e2e QEMU suite, quick matrix (38 scenarios) | CI `e2e.yml` + local |
| `test/run e2e --mode full` | e2e suite, every scenario (79) | CI `e2e.yml` (nightly/release) |
| `test/run e2e --filter <substr>` | e2e scenarios matching one substring | local / dispatch |
| `test/run e2e-list [--mode full]` | list scenarios, run nothing | local |
| `test/run package` | prints CI-only instructions | — (see below) |

Every command maps to exactly **one goal**. There is no "run everything"
switch on purpose — pick the suite you need.

## 1. Unit tests — `test/run unit`

- **What:** ~163 `#[test]` functions covering the ISO9660/MBR/GPT/FAT32/BCD
  parsers, boot-image patchers, layout math, locale tables, download
  helpers, and the safety guards. No root or block devices required.
- **Where the code lives:** `test/unit/*.rs`. Each `src/*.rs` module ends
  with `#[cfg(test)] #[path = "../../test/unit/<name>.rs"] mod tests;`,
  so the test files are physically outside `src/` but still compile as
  part of the crate — they keep access to private items and only build
  under `cfg(test)`.
- **Command:** `test/run unit` → `cargo test --locked`.
- **Single target:** `test/run unit <filter>` forwards the filter to
  `cargo test`, e.g. `test/run unit fat32` runs only `fat32` tests,
  `test/run unit engine::tests::` narrows further.
- **xtask crate:** `test/run unit-xtask` →
  `cargo test --manifest-path test/xtask/Cargo.toml --locked`.
- **CI:** `.github/workflows/ci.yml` job `build-test` runs both on every
  push/PR to `main` (after `fmt --check`, `clippy -D warnings`, and a
  release build). Local runs are optional.

## 2. End-to-end tests — `test/run e2e`

- **What:** runs `rufus-linux` inside QEMU guests (host kernel +
  initramfs) against virtual USB/NVMe/virtio disks, writes real images,
  then boot-checks the result under SeaBIOS/OVMF. Everything is labeled
  "Emulated (QEMU)" — see `docs/TESTING.md`.
- **Harness:** the `test/xtask/` crate (`cargo xtask` alias →
  `test/xtask/Cargo.toml`). Scenario definitions in
  `test/xtask/src/scenario.rs`, golden expectations in `test/e2e/golden/`,
  per-run output in `test/e2e/cache/run/<scenario>/`.
- **Command:** `test/run e2e [args...]` → `cargo xtask e2e [args...]`.
  All harness flags pass through, e.g.:
  - `test/run e2e` — quick matrix (38 scenarios, PR-sized)
  - `test/run e2e --mode full` — all 79 scenarios
  - `test/run e2e --filter ntfs` — only scenarios whose id contains `ntfs`
  - `test/run e2e --jobs 4` — parallel scenarios
  - `test/run e2e --keep` — keep per-scenario disk images for debugging
- **List without running:** `test/run e2e-list` (add `--mode full` for
  the full matrix).
- **Prerequisites (local):** `qemu-system-x86`, `ovmf`, `seabios`,
  `dosfstools`, `ntfs-3g`, `exfatprogs`, `wimtools`, `e2fsprogs`,
  `genisoimage`/`xorriso`, `busybox`, `cpio`, `curl`, `zstd`; a release
  build; and a readable kernel (`E2E_KERNEL` override supported). Full
  list in `docs/TESTING.md`.
- **CI:** `.github/workflows/e2e.yml` — 8 shards on every PR/push to
  `main`, `workflow_dispatch` (quick/full + optional filter), nightly
  cron (full matrix), and as a **release gate** via `workflow_call` from
  `release.yml`. The workflow calls the same harness; locally you run it
  only when debugging a scenario.

## 3. Package tests — CI ONLY

- **What:** installs and exercises every release artifact (.deb, .rpm,
  tar.gz, AppImage, apk, musl tarball, .pkg.tar.zst) inside a clean
  container of its target distro/arch — install, GUI smoke, write test,
  and upgrade path. ~26 matrix entries across x86_64, i686, armv7,
  aarch64, plus a QEMU-system job for the pkexec helper. Scripts live in
  `test/package/`.
- **Why no local command:** it needs the exact release assets and a
  container matrix that only exists in GitHub Actions. `test/run package`
  prints this explanation instead of failing.
- **When it runs (always on GitHub Actions):**
  - **Release gate:** `release.yml` calls `package-tests.yml` with
    `source=release` before publishing — a failed required package
    blocks the release. Experimental entries are reported but
    non-blocking.
  - **PR smoke:** `ci.yml` calls it with `subset=smoke` on pull requests
    (`source=artifacts`).
  - **Manual:** Actions → "Package tests" → Run workflow (pick `tag`
    and `subset`).
- **Results:** aggregated into `docs/PACKAGE-TEST-RESULTS.md` by the
  release workflow.

## 4. Real-hardware reports — `test/hardware-reports/`

Human-submitted validation reports (`*.json` against `schema.json`),
generated/validated by `scripts/hardware-report.py`. They feed
`docs/TEST-RESULTS.md` via `cargo xtask docs`. Not executable tests —
they are evidence collected outside CI.

## Policy

- **Automatic local runs: none.** No test executes on build, on save,
  or via hooks. Invoke `test/run <suite>` explicitly.
- **CI is the source of truth.** Every suite above runs on every
  relevant GitHub Actions event; treat local runs as debugging aids.
- **One command, one goal.** If you need a narrower target, use the
  suite's own filter (`unit <filter>`, `e2e --filter <substr>`).
