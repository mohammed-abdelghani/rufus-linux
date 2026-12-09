# Contributing

Thanks for your interest in rufus-linux. This document covers how to build, test, and propose changes.

## Building

You need a stable Rust toolchain and the X11 development libraries:

```sh
# Debian/Ubuntu
sudo apt install build-essential pkg-config libx11-dev libx11-xcb-dev
# Fedora
sudo dnf install gcc pkgconf-devel libX11-devel libX11-xcb-devel

cargo build --locked --release
# binary: target/release/rufus-linux
```

CI runs the same commands plus `cargo fmt --check` on `ubuntu-latest`, with separate `cargo audit` and `cargo deny` jobs.

## Testing

```sh
cargo test
```

The test suite must run **without root and without real block devices** — it uses in-memory images and fixture files only. Do not add tests that write to real devices or require privileges.

**Warning:** rufus-linux performs destructive disk operations. If you test write paths manually, do it only on a **disposable USB drive** — never on a drive containing data you need, and never on the device hosting your running system.

## Linting, formatting, and documentation

```sh
cargo clippy -- -D warnings
cargo fmt --check
./scripts/check-docs.sh
```

Run `cargo fmt` before committing, and keep formatting-only rewrites out of feature changes. The tree uses default rustfmt style; the generated language table in `src/locale/langs.rs` is excluded via `#[rustfmt::skip]`.

When adding or changing user-visible behavior, update the relevant document under `docs/` and the documentation index in `README.md`.

## Proposing changes

1. Open an issue describing the problem or idea first for anything non-trivial.
2. Fork the repository, create a branch, and open a pull request against `main`.
3. Keep pull requests focused; one logical change per pull request.
4. Ensure `cargo build --locked --release`, `cargo clippy -- -D warnings`, `cargo test`, and `./scripts/check-docs.sh` pass before requesting review.

## License

By contributing, you agree that your contributions are licensed under **GPL-3.0-only**, the same license as this project (see [LICENSE](LICENSE)).
