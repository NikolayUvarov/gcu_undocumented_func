#!/bin/bash
# The site of MIND Core in a tab (215-PRT-0018): web/'s page and scripts with web/build's kernel and packed boot volume,
# written to OUT (web/site by default) as a static host such as GitHub Pages serves it. scripts/build_wasm.sh, run with
# the aarch64 build (aarch64_root/), makes web/build first.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="${1:-$ROOT/web/site}"
for built in kernel.wasm volume.img.gz; do
    [[ -f "$ROOT/web/build/$built" ]] || { echo "no web/build/$built: run scripts/build_wasm.sh with aarch64_root/" >&2; exit 1; }
done
rm -rf "$OUT"
mkdir -p "$OUT/build"
cp "$ROOT/web/"{index.html,page.js,worker.js,mind.js,fat.js,keys.js} "$OUT/"
cp "$ROOT/web/build/"{kernel.wasm,volume.img.gz} "$OUT/build/"
echo ">>> $OUT: $(du -sh "$OUT" | cut -f1)"
