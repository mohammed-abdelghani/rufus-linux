# Licensing

## Project license

The source code of rufus-linux is licensed under **GPL-3.0-only**. The license text is in [LICENSE](../LICENSE), and the crate metadata declares `license = "GPL-3.0-only"` in `Cargo.toml`.

Contributions are expected to be licensed under the same license, as stated in [Contributing](../CONTRIBUTING.md).

## Bundled assets

Files under `assets/` include boot code and images from Rufus, ms-sys, Syslinux, FreeDOS, GRUB2, and UEFI:NTFS. Their provenance and SPDX licenses (including `GPL-2.0-or-later` compatibility with `GPL-3.0-only`) are documented in [Third-party assets and their provenance](../ASSETS.md).

`packaging/` files are project-authored metadata and icons under the project license according to `ASSETS.md`.

## Dependencies

Rust dependencies are managed through `Cargo.toml` and `Cargo.lock`. `deny.toml` defines the license allow-list used by `cargo deny check licenses`. The allow-list includes GPL-3.0-only for the project itself and permissive or compatible licenses such as Apache-2.0, MIT, BSD variants, ISC, Zlib, MPL-2.0, and related identifiers. Run the repository check to verify the current dependency tree:

```sh
cargo deny check licenses
```

## Release metadata note

The build workflow (`.github/workflows/build.yml`) declares `GPL-3.0-only` across Debian, RPM, Arch, and Alpine packages, matching `Cargo.toml`, `LICENSE`, and AppStream metadata.

## Trademarks

No separate trademark policy file exists in the repository. The project describes itself as an independent project and states that it is not affiliated with or endorsed by the Rufus project.
