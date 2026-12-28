#!/usr/bin/env bash
# 800-LNK-0062: builds linkproto's COBS and CRC-32C under Rattle (proofs included) and runs their known-answer tests.
# Usage: tools/rattle/check.sh [dialect|proved|kat|all]   (after tools/rattle/setup.sh; RATTLE_HOME as there)
set -euo pipefail

RATTLE_HOME="${RATTLE_HOME:-$HOME/rattle-toolchain}"
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"
MOD="$HERE/linkproto"
WHAT="${1:-all}"
say() { printf '[rattle-check] %s\n' "$*"; }

[ -x "$RATTLE_HOME/rattle/rattle/build/rattle" ] || { say "no compiler: run tools/rattle/setup.sh first"; exit 1; }
export PATH="$RATTLE_HOME/bin:$PATH"
ln -sfn "$RATTLE_HOME/rattle/rattle" "$MOD/rattle-src"

# The dialect crate must hold linkproto's files unchanged.
for f in cobs.rs crc.rs; do
  cmp -s "$REPO/linkproto/src/$f" "$MOD/dialect/src/$f" || { say "dialect/src/$f differs from linkproto/src/$f"; exit 1; }
done
say "dialect sources equal linkproto/src/{cobs,crc}.rs"

cd "$MOD"
run() { say "$*"; "$@"; }
case "$WHAT" in
  dialect) run bazel test //dialect:linkproto_rs_test ;;
  proved)  run bazel build //proved:linkproto_proved ;;
  kat)     run bazel test //proved_kat:proved_kat_test ;;
  all)
    run bazel test //dialect:linkproto_rs_test
    run bazel build //proved:linkproto_proved
    run bazel test //proved_kat:proved_kat_test
    ;;
  *) say "unknown target: $WHAT"; exit 2 ;;
esac
say "PASS: $WHAT"
