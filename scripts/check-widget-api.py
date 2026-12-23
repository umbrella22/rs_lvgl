#!/usr/bin/env python3
"""Compare widget signatures from Cargo's actual target build with reviewed lists."""
import argparse
import difflib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "scripts" / "widget-api"


def canonical_row(row, target):
    # Bindgen lowers the C va_list array parameter to a pointer on Linux x64.
    # Match the entire sys-only declaration, including its omission reason.
    linux = ("lv_label_set_text_vfmt(* mut lv_obj_t, * const cty :: c_char, "
             "* mut __va_list_tag) -> () | sys-only (unsupported type)\n")
    if target == "x86_64-unknown-linux-gnu" and row == linux:
        return row.replace("* mut __va_list_tag", "va_list")
    return row


def inventory(features):
    cmd = ["cargo", "check", "--lib", "--locked", "-p", "rs_lvgl",
           "--message-format=json-render-diagnostics", *features]
    result = subprocess.run(cmd, cwd=ROOT, check=True, stdout=subprocess.PIPE)
    messages = [json.loads(line) for line in result.stdout.splitlines()]
    outputs = [Path(m["out_dir"]) / "widget-api.txt" for m in messages
               if m.get("reason") == "build-script-executed" and
               (Path(m["out_dir"]) / "widget-api.txt").is_file()]
    if len(outputs) != 1:
        raise RuntimeError(f"expected exactly one widget inventory, got {outputs}")
    rows = outputs[0].read_text().splitlines(keepends=True)
    if not rows or rows != sorted(set(rows)) or not any(r.startswith("lv_label_create(") for r in rows):
        raise RuntimeError("empty, unsorted or duplicate widget inventory")
    target = os.environ.get("CARGO_BUILD_TARGET")
    if not target:
        info = subprocess.check_output(["rustc", "-vV"], text=True, cwd=ROOT)
        target = next(line[6:] for line in info.splitlines() if line.startswith("host: "))
    return [canonical_row(row, target) for row in rows]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="regenerate lists for human review")
    args = parser.parse_args()
    if any(os.environ.get(k) for k in ("LVGL_CONFIG_PATH", "LVGL_EXTRA_HEADERS",
                                      "LVGL_EXTRA_C_DIR", "LVGL_CFLAGS")):
        parser.error("use the bundled LVGL configuration")
    ok = True
    for name, features in (("default", []), ("core", ["--no-default-features"])):
        actual = inventory(features)
        path = BASE / f"{name}.txt"
        if args.write:
            path.parent.mkdir(exist_ok=True)
            path.write_text("".join(actual))
        expected = path.read_text().splitlines(keepends=True)
        if expected != actual:
            sys.stderr.writelines(difflib.unified_diff(expected, actual, str(path), "current"))
            ok = False
        print(f"{name}: {len(actual)} methods, {sum('sys-only' in r for r in actual)} omitted")
    if not ok:
        raise SystemExit("widget API changed; review the diff before using --write")


if __name__ == "__main__":
    main()
