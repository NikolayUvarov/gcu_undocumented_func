#!/usr/bin/env bash
# Builds (000-LNK-0064) the Linux personality suite's Rattle programs into $MIND_TEST_OUT/rattle/: Rattle's own
# proved `cat`, `cobscrc` (linkproto's cobs.rs and crc.rs unchanged, in Rattle's Rust dialect), `heaponly`, `threads` and `callcost`. Nothing built
# here is committed. Without Rattle (tools/rattle/setup.sh, 800-LNK-0062) it says so and builds nothing.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
OUT="${MIND_TEST_OUT:-${TMPDIR:-/tmp}}/rattle"
RATTLE_HOME="${RATTLE_HOME:-$HOME/rattle-toolchain}"
SRC="$RATTLE_HOME/rattle/rattle"
if [ ! -x "$SRC/build/rattle" ] || [ ! -x "$RATTLE_HOME/bin/bazel" ]; then
    echo "SKIP: no Rattle toolchain at $RATTLE_HOME (tools/rattle/setup.sh installs it): no Rattle programs built"
    exit 0
fi
export PATH="$RATTLE_HOME/bin:$PATH"
LIBS="core os access heap global alloc std"
mkdir -p "$OUT"
(cd "$SRC" && bazel build --output_groups=code $(for c in $LIBS; do echo "//library/$c"; done) && bazel build //tests/programs/cat)
cp -f "$SRC/bazel-bin/tests/programs/cat/cat" "$OUT/cat"
build() { # name, directory holding main.rs
    (cd "$SRC" && build/rattle build --unproved --crate-name "$1" --output "$OUT/$1" --library-crates "${LIBS// /,}" \
        $(for c in $LIBS; do echo "$c=bazel-bin/library/$c/$c.rti"; done) "$1=$2/main.rs,core,std")
}
work="$(mktemp -d)"
cp tests/rattle/cobscrc/main.rs linkproto/src/cobs.rs linkproto/src/crc.rs "$work/"
build cobscrc "$work"
rm -rf "$work"
build heaponly "$PWD/tests/rattle/heaponly"
build threads "$PWD/tests/rattle/threads"
build callcost "$PWD/tests/rattle/callcost"
echo "Rattle programs in $OUT: $(cd "$OUT" && ls | tr '\n' ' ')"
