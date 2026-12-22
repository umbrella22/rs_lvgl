#!/usr/bin/env python3
"""Check the actual host rs_lvgl_sys archive for libc symbol collisions."""

import json
import subprocess
import sys

# These names belong to the application's C runtime. Undefined references
# are fine. LVGL's own lv_str* definitions must remain available.
LIBC = set("strcat strchr strcmp strcoll strcpy strlen strncat strncmp strncpy strnlen strnlen_s strrchr".split())
LVGL = {"lv_strcmp", "lv_strncmp", "lv_strlen", "lv_strcpy", "lv_strncpy"}


def check(*flags):
    build = subprocess.run(
        ["cargo", "build", "--locked", "-p", "rs_lvgl_sys", "--lib",
         "--message-format=json-render-diagnostics", *flags],
        check=True, stdout=subprocess.PIPE, text=True,
    )
    (archive,) = [
        path
        for line in build.stdout.splitlines()
        if (msg := json.loads(line))["reason"] == "compiler-artifact"
        and msg["target"]["name"] == "rs_lvgl_sys"
        for path in msg["filenames"] if path.endswith(".rlib")
    ]
    # Mach-O prefixes C linkage names with an underscore.
    options = ["-g", "-U"] if sys.platform == "darwin" else ["-g", "--defined-only"]
    symbols = subprocess.check_output(["nm", *options, archive], text=True)
    names = {fields[-1] for line in symbols.splitlines() if len(fields := line.split()) >= 3}
    if sys.platform == "darwin":
        names = {name.removeprefix("_") for name in names}
    if missing := LVGL - names:
        raise SystemExit(f"Missing LVGL definitions in {archive}: {sorted(missing)}")
    if collisions := LIBC & names:
        raise SystemExit(f"Unexpected libc definitions in {archive}: {sorted(collisions)}")
    print(f"Verified LVGL and libc symbol ownership in {archive}")


if __name__ == "__main__":
    check()
    check("--no-default-features")
