#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

python3 - <<'PY'
from pathlib import Path
import re
import sys
import unicodedata

root = Path.cwd()
errors: list[str] = []

# Documentation files owned by this check. Generated/imported/protected files
# are excluded: CHANGELOG.md, LICENSE, .github templates, vendor/, target/.
doc_paths = [root / "README.md", root / "CONTRIBUTING.md", root / "SECURITY.md", root / "ASSETS.md"]
doc_paths += sorted((root / "docs").glob("*.md"))
doc_paths = [p for p in doc_paths if p.exists()]

def rel(p: Path) -> str:
    return str(p.relative_to(root))

# Optional allow-list for legitimate technical uses of otherwise forbidden terms.
allow_file = root / "scripts" / "check-docs.allow"
allow_patterns = []
if allow_file.exists():
    for line in allow_file.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        try:
            allow_patterns.append(re.compile(line, re.IGNORECASE))
        except re.error as e:
            errors.append(f"{rel(allow_file)}: invalid allow pattern {line!r}: {e}")

def allowed(text: str) -> bool:
    return any(p.search(text) for p in allow_patterns)

forbidden = [
    (r"\bClaude\b", True), (r"\bAnthropic\b", True), (r"\bGPT\b", True),
    (r"\bCopilot\b", True), (r"\bLLM\b", True), (r"\bagent\b", True),
    (r"\bprompt\b", True), (r"\bagent-docs\b", True),
    (r"\bcomprehensive\b", True), (r"\brobust\b", True), (r"\bseamless\b", True),
    (r"\bpowerful\b", True), (r"\bleverage\b", True), (r"\bdelve\b", True),
    (r"\bblazing-fast\b", True), (r"\bcutting-edge\b", True),
    (r"\bstate-of-the-art\b", True), (r"\bbest-in-class\b", True),
    (r"\bPhase\b", False), (r"\bP\d+-\d+\b", True), (r"\bO-\d+\b", True),
]
forbidden_re = [(re.compile(p, re.IGNORECASE if ic else 0), p) for p, ic in forbidden]

explicit_symbols = set("§✓✔✗✘→⇒➜★☆●○■□▲▼►◄↔↕✨🔥🚀")
emoji_re = re.compile("[\U0001F000-\U0001FAFF☀-➿]")

def bad_symbol(ch: str) -> bool:
    if ch in explicit_symbols:
        return True
    if emoji_re.match(ch):
        return True
    return unicodedata.category(ch) == "So" and not (0x2500 <= ord(ch) <= 0x257F)

for path in doc_paths:
    text = path.read_text(encoding="utf-8")
    name = rel(path)

    for i, line in enumerate(text.splitlines(), 1):
        for ch in line:
            if bad_symbol(ch):
                errors.append(f"{name}:{i}: forbidden symbol {ch!r}")
                break
        for rx, pat in forbidden_re:
            m = rx.search(line)
            if m and not allowed(m.group(0)):
                errors.append(f"{name}:{i}: forbidden term {m.group(0)!r} matched {pat}")

    # Language parity: if an Arabic section exists, require the English anchor
    # and RTL wrapper, then compare H2/code-fence counts for README.
    if 'lang="ar"' in text or "<a id=\"arabic\"" in text:
        if '<a id="english"' not in text:
            errors.append(f"{name}: Arabic section is missing the English anchor")
        if '<div dir="rtl" lang="ar">' not in text:
            errors.append(f"{name}: Arabic section is missing <div dir=\"rtl\" lang=\"ar\">")
    if name == "README.md" and '<a id="english"' in text and '<a id="arabic"' in text:
        en = text.split('<a id="arabic"', 1)[0]
        ar = text.split('<a id="arabic"', 1)[1]
        if len(re.findall(r"^##\s+", en, re.M)) != len(re.findall(r"^##\s+", ar, re.M)):
            errors.append("README.md: H2 count differs between languages")
        if en.count("```") != ar.count("```"):
            errors.append("README.md: code block count differs between languages")

# README badge limit: CI status and license only.
readme = (root / "README.md").read_text(encoding="utf-8")
badge_count = len(re.findall(r"(?:img\.shields\.io|/badge\.svg|badge\.svg)", readme))
if badge_count > 2:
    errors.append(f"README.md: {badge_count} badges found, maximum is 2")

# Markdown link and inline-code path checks.
link_re = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
code_re = re.compile(r"`([^`\n]+)`")
heading_re = re.compile(r"^#\s+(.+?)\s*$", re.M)

def slugify(h: str) -> str:
    h = h.strip().lower()
    h = re.sub(r"[^\w\s-]", "", h)
    return re.sub(r"\s+", "-", h)

def headings(path: Path) -> tuple[str | None, set[str]]:
    text = path.read_text(encoding="utf-8")
    m = heading_re.search(text)
    title = m.group(1).strip() if m else None
    slugs = {slugify(x) for x in re.findall(r"^#{1,6}\s+(.+?)\s*$", text, re.M)}
    return title, slugs

repo_top = {p.name for p in root.iterdir() if p.is_file()}
known_roots = ("src/", "docs/", "assets/", "packaging/", "scripts/", ".github/", "vendor/", "agent-docs/")

def check_inline_paths(path: Path, text: str) -> None:
    name = rel(path)
    for span in code_re.findall(text):
        if any(c in span for c in " \t\n"):
            continue
        for tok in re.split(r"\s+", span.strip()):
            tok = tok.strip(".,;:()[]{}<>\"'")
            if not tok or tok.startswith(("/", "~", "$", "%", "-", "#")) or "://" in tok:
                continue
            if tok.startswith("target/") or tok.startswith("agent-docs/"):
                continue
            if "/" in tok:
                if not tok.startswith(known_roots):
                    continue
                cand = root / tok.rstrip("/")
                if not cand.exists():
                    errors.append(f"{name}: code path {tok!r} does not exist")
            elif tok in repo_top:
                pass
            elif "." in tok and tok.rsplit(".", 1)[-1] in {"md", "rs", "toml", "yml", "yaml", "sh", "json", "txt", "lock", "desktop", "xml", "png"}:
                # Bare filenames that are not repository root files are usually
                # image-internal or user-config names (settings.json, install.wim).
                continue

for path in doc_paths:
    text = path.read_text(encoding="utf-8")
    name = rel(path)
    check_inline_paths(path, text)

    for m in link_re.finditer(text):
        dest = m.group(1)
        if dest.startswith(("http://", "https://", "mailto:")):
            continue
        link_text = text[m.start():m.end()].split("]", 1)[0].lstrip("!").lstrip("[").strip()
        file_part, _, frag = dest.partition("#")
        if file_part:
            target = (path.parent / file_part).resolve()
            try:
                target.relative_to(root.resolve())
            except ValueError:
                errors.append(f"{name}: link escapes repository: {dest}")
                continue
            if not target.exists():
                errors.append(f"{name}: broken internal link {dest}")
                continue
            if target.suffix == ".md":
                title, slugs = headings(target)
                if title and link_text and link_text != title:
                    errors.append(f"{name}: link text {link_text!r} does not match title {title!r} in {target.relative_to(root)}")
                if frag and frag not in slugs:
                    errors.append(f"{name}: missing anchor #{frag} in {target.relative_to(root)}")
        else:
            target = path
            _, slugs = headings(target)
            if frag and frag not in slugs:
                errors.append(f"{name}: missing same-file anchor #{frag}")

# README must index every project markdown document.
readme_text = readme
index_files = [root / "README.md", root / "ASSETS.md", root / "CHANGELOG.md", root / "CONTRIBUTING.md", root / "SECURITY.md"]
index_files += sorted((root / "docs").glob("*.md"))
for f in index_files:
    rel_f = f.relative_to(root).as_posix()
    if f == root / "README.md":
        linked = "](README.md)" in readme_text or "](./README.md)" in readme_text
    else:
        linked = f"]({rel_f})" in readme_text or f"](./{rel_f})" in readme_text
    if not linked:
        errors.append(f"README.md: documentation file {rel_f} is not in the index")

# SPDX headers are required only when the repository already uses SPDX markers
# in source or packaging files (not in docs/scripts, which may mention the
# marker while defining this check).
spdx_used = False
spdx_scan_roots = [root / "src", root / "packaging", root / ".cargo"]
spdx_files = []
for d in spdx_scan_roots:
    if d.exists():
        spdx_files.extend(p for p in d.rglob("*") if p.is_file())
for extra in [root / "Cargo.toml", root / "deny.toml"]:
    if extra.exists():
        spdx_files.append(extra)
for p in spdx_files:
    try:
        if "SPDX-License-Identifier" in p.read_text(encoding="utf-8", errors="ignore"):
            spdx_used = True
            break
    except Exception:
        pass
if spdx_used:
    for path in doc_paths:
        if path == root / "ASSETS.md" or path == root / "CHANGELOG.md":
            continue
        if "SPDX-License-Identifier" not in path.read_text(encoding="utf-8"):
            errors.append(f"{rel(path)}: missing SPDX-License-Identifier header")

if errors:
    print("check-docs: FAIL")
    for e in errors:
        print(f"- {e}")
    sys.exit(1)

print(f"check-docs: OK ({len(doc_paths)} files)")
PY
