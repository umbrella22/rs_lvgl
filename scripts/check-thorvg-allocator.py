#!/usr/bin/env python3
"""Exercise the bundled ThorVG compressor with the real LVGL BUILTIN heap."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, default=ROOT / "target/thorvg-allocator")
    args = parser.parse_args()
    out = args.artifacts.resolve()
    out.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    for key in ("LVGL_EXTRA_C_DIR", "LVGL_EXTRA_HEADERS", "LVGL_CFLAGS", "LVGL_SYSROOT",
                "CARGO_BUILD_TARGET"):
        env.pop(key, None)
    env["LVGL_CONFIG_PATH"] = str(ROOT / "rs_lvgl_ui/tests/leak-check/lv_conf.h")
    env["CARGO_TARGET_DIR"] = str(out / "build")

    # Cargo reports the precise build-script output; never search other targets.
    build = ["cargo", "build", "--locked", "-p", "rs_lvgl_sys", "--message-format=json"]
    with (out / "cargo.jsonl").open("w") as stdout, (out / "cargo.log").open("w") as stderr:
        subprocess.run(build, cwd=ROOT, env=env, stdout=stdout, stderr=stderr, check=True)
    messages = [json.loads(line) for line in (out / "cargo.jsonl").read_text().splitlines()]
    package_ids = {
        msg["package_id"] for msg in messages if msg["reason"] == "compiler-artifact"
        and msg["target"]["name"] == "rs_lvgl_sys" and "lib" in msg["target"]["kind"]
    }
    outputs = {
        Path(msg["out_dir"]) for msg in messages if msg["reason"] == "build-script-executed"
        and msg["package_id"] in package_ids
    }
    if len(outputs) != 1:
        raise RuntimeError(f"Expected one native provider output, found {outputs}")
    native = outputs.pop()
    vendor = ROOT / "rs_lvgl_sys/vendor"
    lvgl = vendor / "lvgl-9.6"
    executable = out / "thorvg-allocator"
    archives = [str(native / "liblvgl.a"), str(native / "liblvgl_thorvg.a")]
    if sys.platform.startswith("linux"):
        libraries = ["-Wl,--start-group", *archives, "-Wl,--end-group"]
    elif sys.platform == "darwin":
        libraries = archives
    else:
        raise RuntimeError("This native fixture supports Linux and macOS")

    command = [
        "c++", "-std=c++14", "-DLV_CONF_INCLUDE_SIMPLE=1",
        "-I", str(native / "conf"), "-I", str(lvgl), "-I", str(lvgl / "src"),
        "-I", str(vendor / "include-9.6"), "-I", str(vendor),
        "-I", str(native / "thorvg-conf"), "-include", str(native / "thorvg-conf/config.h"),
        str(ROOT / "rs_lvgl_sys/tests/thorvg_allocator.cpp"),
        *libraries, "-pthread", "-lm", "-o", str(executable),
    ]
    (out / "commands.json").write_text(json.dumps([build, command, [str(executable)]], indent=2) + "\n")
    with (out / "compile.log").open("w") as log:
        subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    with (out / "run.log").open("w") as log:
        result = subprocess.run([str(executable)], cwd=ROOT, env=env,
                                stdout=log, stderr=subprocess.STDOUT, check=False)
    print((out / "run.log").read_text(errors="replace"), end="")
    result.check_returncode()


if __name__ == "__main__":
    main()
