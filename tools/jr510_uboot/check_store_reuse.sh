#!/usr/bin/env bash
# Exercise the POCO capacity boundary in memory using the project's store fixture (100005-MOB-0079).
set -euo pipefail
cd "$(dirname "$0")/../../tests"
out=$(mktemp -d)
trap 'rm -r -- "$out"' EXIT
cat blockstore_host.rs ../tools/jr510_uboot/poco_store_reuse.rs |
    rustc --edition=2021 --test --crate-name poco_store_reuse -C opt-level=2 -C debug-assertions=yes - -o "$out/store"
"$out/store" --exact poco_pair_at_end_of_store --nocapture
