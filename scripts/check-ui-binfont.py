"""Compare eager and on-demand CJK rendering in a separate native configuration."""
import argparse
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--font", required=True, type=Path, help="trusted NotoSansSC-Regular.ttf")
    parser.add_argument("--converter", default="lv_font_conv", help="lv_font_conv 1.5.3")
    parser.add_argument("--artifacts", type=Path, default=ROOT / "target/binfont")
    args = parser.parse_args()
    out = args.artifacts.resolve()
    out.mkdir(parents=True, exist_ok=True)
    font = out / "test.bin"
    subprocess.run([args.converter, "--format", "bin", "--size", "16", "--bpp", "4",
                    "--no-compress", "--no-kerning", "--font", str(args.font.resolve(strict=True)),
                    "-r", "0x4e00-0x51ff", "--symbols", "中文显示列表滚动页面测试字体按需加载读写缓存",
                    "-o", str(font)], check=True)
    env = dict(os.environ, LVGL_CONFIG_PATH=str(ROOT / "rs_lvgl_ui/tests/binfont/lv_conf.h"),
               RS_LVGL_TEST_FONT=str(font))
    subprocess.run(["cargo", "test", "-p", "rs_lvgl_ui", "--locked", "--offline", "--release",
                    "--no-default-features", "--features", "alloc", "--target-dir", str(out / "build"),
                    "--test", "binfont", "--", "--include-ignored", "--test-threads=1", "--nocapture"],
                   check=True, cwd=ROOT, env=env)


if __name__ == "__main__":
    main()
