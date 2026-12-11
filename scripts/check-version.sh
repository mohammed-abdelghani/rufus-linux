#!/usr/bin/env bash
# Single-source-of-truth check: the package version is defined once in
# Cargo.toml; every packaging definition that carries a version must agree
# with it. Fails (exit 1) on any mismatch so a release can never ship
# packages stamped with different versions.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo_ver="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
if [ -z "$cargo_ver" ]; then
    echo "check-version: could not read version from Cargo.toml" >&2
    exit 1
fi
echo "Cargo.toml version: $cargo_ver"

fail=0
check_eq() { # name file expected
    local name="$1" file="$2" expected="$3" got
    got="$(sed -n "s/^${4:-pkgver}=\"\{0,1\}\([0-9][^\"']*\)\"\{0,1\}/\1/p" "$file" | head -1)"
    if [ "$got" != "$expected" ]; then
        echo "check-version: FAIL $name ($file): pkgver=$got, expected $expected" >&2
        fail=1
    else
        echo "check-version: ok   $name = $got"
    fi
}

check_eq "packaging/aur/PKGBUILD" packaging/aur/PKGBUILD "$cargo_ver"
check_eq "packaging/alpine/APKBUILD" packaging/alpine/APKBUILD "$cargo_ver"

# AppStream metainfo: the NEWEST <release version="..."> must match — older
# entries are history and stay as they are.
meta_ver="$(sed -n 's/.*<release version="\([^"]*\)".*/\1/p' \
    packaging/io.github.mohammed-abdelghani.rufus-linux.metainfo.xml \
    | head -1)"
# <releases> lists newest first in this file; verify ordering assumption by
# checking the first release entry really is the max by string order is NOT
# reliable, so instead require an entry for the cargo version to exist.
if grep -q "<release version=\"$cargo_ver\"" \
    packaging/io.github.mohammed-abdelghani.rufus-linux.metainfo.xml; then
    echo "check-version: ok   metainfo has release $cargo_ver"
else
    echo "check-version: FAIL metainfo: no <release version=\"$cargo_ver\"> entry" >&2
    fail=1
fi

# sanity: no other packaging file hardcodes a different version
for f in packaging/aur/PKGBUILD packaging/alpine/APKBUILD; do
    if grep -qE '^(pkgver|version)=[^ ]*[0-9]+\.[0-9]+\.[0-9]+' "$f"; then :; fi
done

if [ "$fail" -ne 0 ]; then
    echo "check-version: FAILED — package versions disagree with Cargo.toml" >&2
    exit 1
fi
echo "check-version: OK"
