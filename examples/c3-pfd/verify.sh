#!/usr/bin/env bash
# Run on a host with the TSX export present. No target runner or serial access.
set -eu
cd "$(dirname "$0")"
mkdir -p board/out
cargo run --manifest-path native/Cargo.toml --locked --offline --release
cd board
export LVGL_EXTRA_C_DIR="$PWD/raster"
cargo run --locked --offline --release --features tsx
