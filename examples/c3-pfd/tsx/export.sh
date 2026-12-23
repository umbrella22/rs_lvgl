#!/usr/bin/env bash
# Export to a new directory so a failed compile never overwrites a good bundle.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=${EMBEDTS_ROOT:-"$here/../../../../EmbedTypescript"}
cli=${EMBEDTS_CLI:-"$root/target/debug/embedts"}
out=${1:-"$here/../board/app"}
if [ -e "$out" ]; then
    echo "Choose a new output directory. Already exists: $out" >&2
    exit 1
fi
"$cli" build "$here/scripts/main.tsx" --sdk "$root/packages/sdk" \
  --mode static --target riscv32imc-unknown-none-elf --emit rust \
  --out "$out" --locked --offline
