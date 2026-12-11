#!/usr/bin/env python3
"""Convert a 'Hardware test report' GitHub issue into a validated
tests/hardware-reports/*.json file.

Usage:
    scripts/hardware-report.py ISSUE_JSON [--out tests/hardware-reports]

ISSUE_JSON is a JSON file with the issue's form fields, e.g. produced by:

    gh issue view 123 --json body -q .body > /tmp/body.txt
    # or: gh api repos/{owner}/{repo}/issues/123 --jq '.body'

The script understands two input shapes:
  * the raw issue body text (form fields as "Label: value" lines is NOT
    guaranteed; GitHub issue forms store fields in the body as
    "### Label\\n\\nvalue" sections), or
  * a JSON object mapping field ids to values.

It validates the result against tests/hardware-reports/schema.json and
writes <slug>-<date>.json. Fails loudly on missing/invalid fields.
"""

import argparse
import json
import re
import sys
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCHEMA_PATH = ROOT / "tests" / "hardware-reports" / "schema.json"

# issue-form field id -> schema property
FIELD_MAP = {
    "date": "date",
    "tester": "tester",
    "version": "rufus_version",
    "machine": "machine_model",
    "package": "package",
    "firmware_mode": "firmware",
    "secure_boot": "secure_boot_note",
    "usb_device": "usb_device",
    "iso": "iso",
    "settings": "settings",
    "result": "result",
    "notes": "notes",
    "log": "log_file",
}

RESULT_MAP = {
    "Write succeeded and target booted the image": "write-and-boot-ok",
    "Write succeeded but boot failed": "write-ok-boot-failed",
    "Write failed with an error": "write-failed",
    "Write succeeded, boot not tested": "write-ok-boot-untested",
}

DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def load_schema() -> dict:
    return json.loads(SCHEMA_PATH.read_text(encoding="utf-8"))


def validate(report: dict, schema: dict) -> list[str]:
    """Minimal validator for the subset of JSON Schema we use."""
    errors = []
    props = schema.get("properties", {})
    for key in schema.get("required", []):
        if key not in report or report[key] in (None, ""):
            errors.append(f"missing required field: {key}")
    for key, value in report.items():
        spec = props.get(key)
        if spec is None:
            errors.append(f"unknown field: {key}")
            continue
        if spec.get("type") == "string" and not isinstance(value, str):
            errors.append(f"{key}: must be a string")
        if "pattern" in spec and isinstance(value, str) and not re.match(spec["pattern"], value):
            errors.append(f"{key}: does not match {spec['pattern']}")
        if "enum" in spec and value not in spec["enum"]:
            errors.append(f"{key}: {value!r} not in {spec['enum']}")
    return errors


def parse_issue_body(text: str) -> dict:
    """Parse a GitHub issue-form body ('### Label\\n\\nvalue' sections)."""
    fields = {}
    # sections start with '### <label>'; the label text maps back to ids
    label_to_id = {
        "Date of test (YYYY-MM-DD)": "date",
        "Tester name or handle": "tester",
        "rufus-linux version": "version",
        "Machine model": "machine",
        "Firmware mode used for the test": "firmware_mode",
        "Secure Boot state during the test": "secure_boot",
        "USB device model and vendor": "usb_device",
        "ISO or image used": "iso",
        "Settings used": "settings",
        "Result": "result",
        "Notes": "notes",
        "rufus.log contents (paste if you cannot attach)": "log",
    }
    parts = re.split(r"(?m)^###\s+", text)
    for part in parts[1:]:
        label, _, value = part.partition("\n")
        label = label.strip()
        value = value.strip()
        fid = label_to_id.get(label)
        if fid:
            fields[fid] = value
    return fields


def slugify(s: str) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", s.lower()).strip("-")
    return s or "tester"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("issue_json", help="path to a JSON file: either a field map or {\"body\": \"...\"}")
    ap.add_argument("--out", default=str(ROOT / "tests" / "hardware-reports"))
    args = ap.parse_args()

    raw = json.loads(Path(args.issue_json).read_text(encoding="utf-8"))
    if isinstance(raw, dict) and "body" in raw and isinstance(raw["body"], str):
        fields = parse_issue_body(raw["body"])
    elif isinstance(raw, dict):
        fields = raw
    else:
        print("error: input must be a JSON object", file=sys.stderr)
        return 2

    report = {}
    for fid, value in fields.items():
        key = FIELD_MAP.get(fid)
        if key is None:
            continue
        if isinstance(value, str):
            value = value.strip()
        if not value:
            continue
        report[key] = value

    # compose the firmware string from mode + secure boot answer
    fw_mode = report.pop("firmware_mode", None)
    sb = report.pop("secure_boot_note", None)
    if fw_mode:
        firmware = fw_mode
        if sb and sb != "Unknown / not checked":
            firmware += f", Secure Boot {sb.lower()}"
        report["firmware"] = firmware
    elif sb:
        report["firmware"] = f"Secure Boot {sb.lower()}"

    if report.get("result") in RESULT_MAP:
        report["result"] = RESULT_MAP[report["result"]]

    # log paste -> notes; a real attachment is recorded by filename only
    log_text = report.pop("log_file", "")
    if log_text and len(log_text) > 200:
        # pasted log: keep a pointer in notes, do not store the blob
        report.setdefault("notes", "")
        if report["notes"]:
            report["notes"] += " "
        report["notes"] += "[rufus.log pasted in issue body]"
    report.setdefault("notes", "")
    report.setdefault("log_file", "")

    schema = load_schema()
    errors = validate(report, schema)
    if errors:
        for e in errors:
            print(f"error: {e}", file=sys.stderr)
        return 1

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    slug = slugify(report["tester"])
    fname = out_dir / f"{slug}-{report['date']}.json"
    if fname.exists():
        print(f"error: {fname} already exists — refusing to overwrite", file=sys.stderr)
        return 1
    fname.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {fname}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
