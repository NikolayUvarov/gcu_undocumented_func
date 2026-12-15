#!/usr/bin/env bash
# Use the U-Boot work directory's host libfdt and the freshly compiled board tree.
set -euo pipefail
o="$(realpath "${1:?U-Boot build.sh --work directory}")"
cd "$(dirname "$0")"
t=$(mktemp -d)
trap 'rm -f "$t/check" "$t/table" "$t/with-wcn.dtb"; rmdir "$t"' EXIT
cc -Wall -Wextra -Werror -fsanitize=address,undefined -I "$o/src/scripts/dtc/libfdt" \
    wcn_handoff_check.c "$o"/build/scripts/dtc/libfdt/*.o -o "$t/check"
rustc --edition=2021 wcn_handoff_check.rs -o "$t/table"
"$t/check" < "$o/build/arch/arm/dts/jr510-frost.dtb" > "$t/with-wcn.dtb"
"$t/table" "$t/with-wcn.dtb"
