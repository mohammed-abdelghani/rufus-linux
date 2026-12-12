# Development

## Repository layout

```text
.
├── src/                  Rust source (product code only)
│   ├── gui/              graphical interface
│   └── locale/           generated localization tables
├── assets/               bundled boot assets and icons
├── packaging/            desktop entry, icon, AppStream metadata
├── docs/                 project documentation
├── scripts/              repository checks
├── .github/              CI, release workflow, issue templates
├── test/                 ALL tests: unit, e2e harness, fixtures, goldens
│   ├── run                test dispatcher (see test/README.md)
│   ├── unit/              unit tests extracted from src/
│   ├── e2e/               e2e fixtures, goldens, reports
│   ├── package/           per-package install/upgrade test scripts
│   ├── hardware-reports/  human-submitted real-hardware reports
│   └── xtask/             e2e harness crate (cargo xtask)
├── Cargo.toml            package metadata and dependencies
├── Cargo.lock            locked dependency graph
├── deny.toml             cargo-deny license allow-list
├── LICENSE               GPL-3.0-only text
├── README.md             project overview and documentation index
├── CONTRIBUTING.md       contribution rules
├── SECURITY.md           vulnerability reporting policy
├── ASSETS.md             third-party asset provenance
└── CHANGELOG.md          release history
```

Generated or vendored directories are kept separate: `target/` is build output, `vendor/` contains vendored dependency material, and `.cargo/` contains cargo configuration.

## Build and test workflow

The project is a single crate. The commands used by CI are:

```sh
cargo fmt --check
cargo build --locked --release
cargo clippy -- -D warnings
./test/run unit
```

Additional repository checks:

```sh
cargo deny check licenses
./scripts/check-docs.sh
```

Tests must run without root and without real block devices. They use in-memory images, fixture data, and parser tests. Do not add tests that write to real devices or require privileges.

## Code conventions

- Edition 2021, stable Rust.
- `anyhow` for engine-level errors and `thiserror` for parser/module error types.
- `tracing` for diagnostic logs; `RUST_LOG` controls the filter.
- clap derive for CLI parsing.
- Serde for settings persistence.
- No C/C++ GUI stack; GUI rendering is `winit` + `softbuffer`.
- Formatting-only changes should stay separate from functional changes.
- `src/locale/langs.rs` is generated; do not edit it by hand.

## CI

`.github/workflows/ci.yml` runs formatting, locked release build, clippy with warnings denied, and tests on `ubuntu-latest`. It also has separate `cargo audit` and `cargo deny check licenses` jobs. `.github/workflows/release.yml` builds packages for four Linux targets on tag pushes or manual dispatch.

## Adding a feature

1. Identify the module boundary: CLI parsing in `main.rs`, behavior in `engine.rs`, parsing in the format modules, GUI state in `gui/`.
2. Keep destructive-operation checks in the engine path, not only in the UI.
3. Add unit tests that do not require devices.
4. Update the relevant documentation and the README index when adding a new `.md` file.
5. Run formatting, clippy, tests, and the documentation check before committing.

## Generated files

`src/locale/langs.rs` and the per-language tables are generated from upstream Rufus `.po` data plus project-specific strings. Regenerate them with the project's i18n tooling rather than editing generated tables manually.
