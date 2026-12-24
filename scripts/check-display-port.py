#!/usr/bin/env python3
"""Link and run the RGB565 partial flush fixture against two isolated LVGL trees."""

import argparse
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROBE = ROOT / "scripts/fixtures/lvgl_display_port.c"


def check(tree: Path, major: int, jobs: int) -> None:
    sources = sorted((tree / "src").rglob("*.c"))
    if not sources or not (tree / "lvgl.h").is_file():
        raise ValueError(f"Missing LVGL sources in {tree}")
    cc = os.environ.get("CC", "cc")
    flags = [cc, "-std=c11", "-DLV_CONF_SKIP=1", "-DLV_DRAW_BUF_STRIDE_ALIGN=4", "-I", tree]
    with tempfile.TemporaryDirectory() as tmp:
        def compile_one(item):
            index, source = item
            obj = Path(tmp) / f"{index}.o"
            subprocess.run([*flags, "-c", source, "-o", obj], check=True)
            return obj

        with ThreadPoolExecutor(max_workers=jobs) as pool:
            objects = list(pool.map(compile_one, enumerate(sources)))
        binary = Path(tmp) / "display"
        subprocess.run(
            [*flags, f"-DEXPECTED_MAJOR={major}", PROBE, *objects, "-lm", "-o", binary],
            check=True,
        )
        for _ in range(3):
            subprocess.run([binary], check=True, timeout=15)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, required=True, help="Trusted LVGL 10 source tree")
    parser.add_argument("--jobs", type=int, default=min(8, os.cpu_count() or 1))
    args = parser.parse_args()
    check(ROOT / "rs_lvgl_sys/vendor/lvgl-9.6", 9, args.jobs)
    check(args.upstream.resolve(), 10, args.jobs)


if __name__ == "__main__":
    main()
