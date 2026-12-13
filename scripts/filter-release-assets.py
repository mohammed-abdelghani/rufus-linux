#!/usr/bin/env python3
"""Filter release assets by per-package boot-test results.

Reads the merged package-test report.json, keeps only the package files
whose EVERY test entry passed, and drops everything else (failed or never
tested). Writes the surviving flat asset tree to --out plus a
failed.json describing what was excluded and why.

Usage:
  filter-release-assets.py --assets DL_DIR --report report.json \
      --out OUT_DIR --failed failed.json

Exit status: 0 when at least one asset survived, 1 when nothing did.
"""
import argparse
import json
import pathlib
import shutil
import sys

ASSET_EXTS = (".deb", ".rpm", ".tar.gz", ".apk", ".AppImage", ".pkg.tar.zst")


def is_asset(name: str) -> bool:
    return name.endswith(ASSET_EXTS)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--assets", required=True, help="merged dist-* download dir")
    ap.add_argument("--report", required=True, help="merged package-test report.json")
    ap.add_argument("--out", required=True, help="output asset dir (created flat)")
    ap.add_argument("--failed", required=True, help="json output of excluded assets")
    a = ap.parse_args()

    rep = json.loads(pathlib.Path(a.report).read_text())

    # group results by package file name; a package ships only when every
    # entry covering it passed
    verdicts = {}
    for r in rep.get("results", []):
        pkg = r.get("package")
        if not pkg:
            continue
        v = verdicts.setdefault(pkg, {"fail": [], "pass": 0, "experimental": bool(r.get("experimental"))})
        if r.get("status") == "fail":
            v["fail"].append(r)
        elif r.get("status") == "pass":
            v["pass"] += 1
        v["experimental"] = v["experimental"] or bool(r.get("experimental"))

    src = pathlib.Path(a.assets)
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)

    kept, dropped = [], []
    for f in sorted(src.rglob("*")):
        if not f.is_file() or not is_asset(f.name):
            continue
        name = f.name
        v = verdicts.get(name)
        if v is None:
            dropped.append({"package": name, "reason": "no boot-test result",
                            "experimental": False, "checks": []})
            continue
        if v["fail"]:
            checks = []
            for r in v["fail"]:
                for c in r.get("checks", []):
                    if c.get("status") == "fail":
                        checks.append({"distro": r.get("distro"), "check": c.get("name"),
                                       "detail": c.get("detail", "")})
            dropped.append({"package": name, "reason": "boot test failed",
                            "experimental": v["experimental"], "checks": checks})
            continue
        if v["pass"] == 0:
            dropped.append({"package": name, "reason": "no passing boot-test result",
                            "experimental": v["experimental"], "checks": []})
            continue
        shutil.copy2(f, out / name)
        kept.append(name)

    pathlib.Path(a.failed).parent.mkdir(parents=True, exist_ok=True)
    pathlib.Path(a.failed).write_text(json.dumps(
        {"tag": rep.get("tag", ""), "kept": kept, "dropped": dropped}, indent=2) + "\n")

    print(f"assets: {len(kept)} kept, {len(dropped)} dropped")
    for d in dropped:
        print(f"  DROP {d['package']}: {d['reason']}")
    return 0 if kept else 1


if __name__ == "__main__":
    sys.exit(main())
