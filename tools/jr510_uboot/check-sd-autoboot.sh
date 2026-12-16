#!/usr/bin/env bash
# Use the enrolled build's real DTB and libfdt to check local and USB handoffs.
set -euo pipefail
o="$(realpath "${1:?U-Boot build.sh --work directory}")"
cd "$(dirname "$0")"
grep -qx 'CONFIG_MIND_SD_AUTOBOOT=y' "$o/build/.config"
t=$(mktemp -d)
trap 'rm -f "$t/check" "$t/table" "$t/wcn" "$t/card.dtb"; rmdir "$t"' EXIT
cc -Wall -Wextra -Werror -fsanitize=address,undefined -I "$o/src/scripts/dtc/libfdt" \
    sd_tree_check.c "$o"/build/scripts/dtc/libfdt/*.o -o "$t/check"
rustc --edition=2021 sd_tree_check.rs -o "$t/table"
for mode in usb local host; do
    "$t/check" "$mode" < "$o/build/arch/arm/dts/jr510-frost.dtb" > "$t/card.dtb"
    "$t/table" "$t/card.dtb" "$mode"
done
if grep -qx 'CONFIG_MIND_SD_WCN_TOUCH=y' "$o/build/.config"; then
    grep -qx 'CONFIG_MIND_SD_WCN=y' "$o/build/.config"
    extra=()
    if grep -qx 'CONFIG_MIND_SD_WCN_DSI=y' "$o/build/.config"; then extra=(-DCHECK_DSI); fi
    if grep -qx 'CONFIG_MIND_SD_WCN_ACCEL=y' "$o/build/.config"; then extra+=(-DCHECK_ACCEL); fi
    cc -Wall -Wextra -Werror -fsanitize=address,undefined -DCHECK_PAIRED "${extra[@]}" -I "$o/src/scripts/dtc/libfdt" \
        sd_tree_check.c "$o"/build/scripts/dtc/libfdt/*.o -o "$t/check"
    rustc --edition=2021 wcn_handoff_check.rs -o "$t/wcn"
    for mode in usb local host; do
        for radio in wcn absent; do
            for panel in touch absent; do
                "$t/check" "$mode" "$radio" "$panel" < "$o/build/arch/arm/dts/jr510-frost.dtb" > "$t/card.dtb"
                "$t/table" "$t/card.dtb" "$mode"
                if [[ $radio == wcn ]]; then "$t/wcn" "$t/card.dtb"; fi
            done
        done
    done
fi
