#!/usr/bin/env bash
# Compose the GitHub release notes for a tag from REAL artifacts only:
#   - the CHANGELOG.md section for this version (checked out at the tag)
#   - the per-package test report produced by the package-tests gate
#   - the merged emulated-e2e report produced by the e2e gate (optional:
#     pass "none" to omit the e2e section)
#
# Usage: gen-release-notes.sh TAG CHANGELOG_DIR PKG_REPORT_DIR E2E_REPORT_JSON|none OUT.md
# Fails loudly if a required input is missing — notes are never invented.
set -euo pipefail

TAG="${1:?tag}"
CHANGELOG_DIR="${2:?changelog dir}"
PKG_REPORT_DIR="${3:?package report dir}"
E2E_REPORT="${4:?e2e report.json or 'none'}"
OUT="${5:?output file}"

VER="${TAG#v}"
CHANGELOG="$CHANGELOG_DIR/CHANGELOG.md"
[ -f "$CHANGELOG" ] || { echo "gen-release-notes: $CHANGELOG missing" >&2; exit 1; }

# per-package report.md produced by test/package/merge-report.py
PKG_MD="$(find "$PKG_REPORT_DIR" -name report.md | head -1)"
[ -n "$PKG_MD" ] && [ -f "$PKG_MD" ] || { echo "gen-release-notes: no report.md under $PKG_REPORT_DIR" >&2; exit 1; }

HAVE_E2E=0
if [ "$E2E_REPORT" != "none" ] && [ -f "$E2E_REPORT" ]; then
    HAVE_E2E=1
fi

# extract this version's changelog section: from "## [X.Y.Z]" to the next "## ["
SECTION="$(awk -v ver="$VER" '
    $0 ~ "^## \\[" ver "\\]" { on=1 }
    on && $0 ~ "^## \\[" && $0 !~ "^## \\[" ver "\\]" { on=0 }
    on { print }
' "$CHANGELOG")"
[ -n "$SECTION" ] || { echo "gen-release-notes: no CHANGELOG section for $VER" >&2; exit 1; }
# drop the "## [X.Y.Z] - date" heading — the notes already title the release
SECTION="$(printf '%s\n' "$SECTION" | tail -n +2)"

E2E_SECTION=""
if [ "$HAVE_E2E" = "1" ]; then
E2E_TOTALS="$(python3 - "$E2E_REPORT" <<'PY'
import json, sys
rep = json.load(open(sys.argv[1]))
t = rep.get("totals", {})
print(f"{t.get('passed','?')} passed, {t.get('failed','?')} failed, {t.get('skipped','?')} skipped")
PY
)"
E2E_SCENARIOS="$(python3 - "$E2E_REPORT" <<'PY'
import json, sys
rep = json.load(open(sys.argv[1]))
res = rep.get("results", [])
print(len(res))
PY
)"

E2E_SECTION="## Emulated e2e suite

QEMU guest suite: **$E2E_TOTALS** across $E2E_SCENARIOS scenarios
(emulated, not real hardware). Full per-scenario table:
\`docs/TEST-RESULTS.md\` on \`main\`; per-package matrix:
\`docs/PACKAGE-TEST-RESULTS.md\`.
"
fi

# strip the report's own H1 so it nests cleanly under our section
PKG_TABLE="$(tail -n +2 "$PKG_MD")"

cat > "$OUT" <<EOF
## $TAG

$SECTION

## Package test results (pre-publish gate)

Every release asset was installed and exercised inside a clean environment
of its target system before this release was published. Environments are
labeled honestly: **Container** (clean distro image), **Emulated (QEMU
user-mode)** (foreign-arch container via binfmt) and **Emulated (QEMU
system)** (full VM). None of these is real hardware; real-hardware
reports live in \`test/hardware-reports/\`.

$PKG_TABLE

$E2E_SECTION
## Verifying your download

\`\`\`sh
gh release download $TAG -p 'SHA256SUMS.txt' -p 'SHA512SUMS.txt' -p 'SHA256SUMS.txt.bundle'
sha256sum -c SHA256SUMS.txt        # or: sha512sum -c SHA512SUMS.txt
# cosign keyless signature over the checksum manifest:
cosign verify-blob --bundle SHA256SUMS.txt.bundle SHA256SUMS.txt
\`\`\`

SLSA build-provenance attestations are published for every asset:
\`gh attestation verify <asset> --repo ${GITHUB_REPOSITORY:-mohammed-abdelghani/rufus-linux}\`.

## Known limitations

- The musl tarballs and the Alpine \`.apk\` are **CLI-only**: the GUI
  (softbuffer -> tiny-xlib -> libX11) cannot be statically linked.
- AppImage privilege elevation goes through \`pkexec\` against the
  packaged install path; the FUSE-mounted AppDir is not polkit-visible,
  so privileged writes need the packaged install (deb/rpm/pacman/apk).
- riscv64 builds are **experimental** until real-world feedback.
- Flatpak/Snap are intentionally not shipped: raw block-device access
  and polkit elevation conflict with their sandbox models.
- All functional verification is emulated/containerized; see
  docs/SAFETY.md and docs/TEST-RESULTS.md for exactly what is and is not
  covered.

> **Early-stage software (0.x).** This release passed the automated
> emulated gates above, but it has not been validated on physical
> hardware by the project. Test on non-critical media first.
EOF

echo "gen-release-notes: wrote $OUT"
