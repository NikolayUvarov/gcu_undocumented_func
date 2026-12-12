#!/usr/bin/env bash
# One run of MIND Core on the POCO C40 with no hands (100005-MOB-0029): the volume is built, written to vendor_boot_a
# over fastboot, the phone restarted, and the script waits for it to come back to fastboot by itself.
#
# Usage: tools/jr510_uboot/run-on-phone.sh SOURCE [options]
#   SOURCE              a tree with a built aarch64_root/ (./04_make_usb_image_aarch64.sh or 02_build.sh made it), a
#                       directory of the volume's files, or a MIND aarch64 disk image (.img)
#   --minutes N         MIND restarts after N minutes, into fastboot (default 10; 0: it stays, and coming back needs hands)
#   --autorun FILE      this autorun.msh instead of the restart (end it with `reboot -f` to come back by itself)
#   --mode iso|mbr      iso (default): a live boot from memory; mbr: a disk, so MIND looks for its volume on its disks
#   --uboot IMG         write IMG (build.sh's uboot-jr510.img) to boot_a first
#   --no-wait           do not wait for fastboot to come back
#   --timeout S         seconds to wait beyond the N minutes (default 240)
#   --label TEXT        a word for the run's directory
#   --build-only        build vendor_boot-mind.img and stop; the phone is not touched
# Every phone action holds ~/.local/share/mind-bench/poco/phone.lock (flock, up to an hour), as the phone's other
# agents do. Each run leaves its image, run.json and log in ~/.local/share/mind-bench/poco/runs/<UTC>-<label>/.
# Writes only boot_a (with --uboot) and vendor_boot_a; never set_active, never another partition.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
FASTBOOT="${FASTBOOT:-/home/un/Android/platform-tools/fastboot}"
BENCH="$HOME/.local/share/mind-bench/poco"
LOCK="${MIND_POCO_LOCK:-$BENCH/phone.lock}"
BUSID="${MIND_POCO_BUSID:-10-2}"
FASTBOOT_ID="31ef:4ee0"  # the phone's bootloader in fastboot; the tablet on the same port is 0bb4:0c01

die() { echo "run-on-phone: $*" >&2; exit 1; }
[[ $# -ge 1 ]] || die "SOURCE missing (the usage is at the top of the script)"
SOURCE="$1"; shift
MINUTES=10; AUTORUN=""; MODE=iso; UBOOT=""; WAIT=1; EXTRA=240; LABEL=run; BUILD_ONLY=0
while (($#)); do
    case "$1" in
        --minutes) MINUTES="${2:?}"; shift 2 ;;
        --autorun) AUTORUN="$(realpath "${2:?}")"; shift 2 ;;
        --mode) MODE="${2:?}"; shift 2 ;;
        --uboot) UBOOT="$(realpath "${2:?}")"; shift 2 ;;
        --no-wait) WAIT=0; shift ;;
        --timeout) EXTRA="${2:?}"; shift 2 ;;
        --label) LABEL="${2:?}"; shift 2 ;;
        --build-only) BUILD_ONLY=1; shift ;;
        *) die "unknown option $1" ;;
    esac
done
[[ $LABEL =~ ^[A-Za-z0-9._-]+$ ]] || die "--label: letters, digits, . _ - only"
[[ -z $UBOOT || -f $UBOOT ]] || die "--uboot $UBOOT: no such file"

RUN="$BENCH/runs/$(date -u +%Y%m%dT%H%M%SZ)-$LABEL"
mkdir -p "$RUN"
LOG="$RUN/log"
say() { echo "[$(date -u +%H:%M:%S)] $*" | tee -a "$LOG"; }

say "building the volume from $SOURCE"
args=("$SOURCE" --out "$RUN/vendor_boot-mind.img" --minutes "$MINUTES" --mode "$MODE")
[[ -n $AUTORUN ]] && args+=(--autorun "$AUTORUN")
python3 "$HERE/ramvol.py" "${args[@]}" | tee -a "$LOG"
if ((BUILD_ONLY)); then say "built: $RUN/vendor_boot-mind.img"; exit 0; fi

fb() { sudo -n "$FASTBOOT" "$@"; }
present() { [[ -n "$(fb devices 2>/dev/null)" ]]; }
# The phone's line in usbipd's list: attached to WSL when it is the phone's fastboot, never when it is another device.
attach() {
    local line
    line="$(powershell.exe -NoProfile -Command "usbipd list" 2>/dev/null | tr -d '\r' | awk -v b="$BUSID" '$1 == b')" || return 1
    [[ -n $line ]] || return 1
    if [[ $line != *"$FASTBOOT_ID"* ]]; then
        echo "busid $BUSID is not the phone's fastboot ($FASTBOOT_ID): $line" >> "$LOG"
        return 1
    fi
    [[ $line == *Attached* ]] && return 0
    powershell.exe -NoProfile -Command "usbipd attach --wsl --busid $BUSID" >> "$LOG" 2>&1 || return 1
}
wait_fastboot() {
    local until=$((SECONDS + $1))
    while ((SECONDS < until)); do
        present && return 0
        attach || true
        sleep 5
    done
    return 1
}
wait_gone() {
    local until=$((SECONDS + $1))
    while ((SECONDS < until)); do present || return 0; sleep 2; done
    return 1
}
var() { fb getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: //p" | head -1; }

exec 9>"$LOCK"
say "waiting for the phone's lock"
flock -w 3600 9 || die "the phone's lock was not free within an hour"
say "lock taken; looking for fastboot on busid $BUSID"
wait_fastboot 60 || die "the phone is not in fastboot. It needs hands: hold Power + Volume Down about 10 s, then run again"
product="$(var product)"; unlocked="$(var unlocked)"; slot="$(var current-slot)"
say "fastboot: product $product, unlocked $unlocked, current slot $slot"
[[ $product == frost && $unlocked == yes && $slot == a ]] || die "not the unlocked POCO C40 on slot a: nothing written"

if [[ -n $UBOOT ]]; then
    say "writing boot_a: $UBOOT ($(sha256sum "$UBOOT" | cut -c1-16)…)"
    fb flash boot_a "$UBOOT" 2>&1 | tr -d '\r' | tee -a "$LOG"
fi
say "writing vendor_boot_a: $(sha256sum "$RUN/vendor_boot-mind.img" | cut -c1-16)…"
fb flash vendor_boot_a "$RUN/vendor_boot-mind.img" 2>&1 | tr -d '\r' | tee -a "$LOG"
say "restarting"
fb reboot 2>&1 | tr -d '\r' | tee -a "$LOG"
started=$SECONDS
python3 - "$RUN" "$MINUTES" "$MODE" "$UBOOT" <<'EOF'
import json, sys, time
run, minutes, mode, uboot = sys.argv[1:]
info = json.load(open(f"{run}/vendor_boot-mind.json"))
info.update(started_utc=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()), minutes=int(minutes), uboot=uboot or None)
json.dump(info, open(f"{run}/run.json", "w"), indent=1)
EOF

if ((WAIT == 0)) || { ((MINUTES == 0)) && [[ -z $AUTORUN ]]; }; then
    say "not waiting: MIND stays until it restarts (hands: hold Power + Volume Down about 10 s)"
    exit 0
fi
wait_gone 90 || say "the phone did not leave fastboot within 90 s"
budget=$((MINUTES * 60 + EXTRA))
say "waiting up to $budget s for fastboot to come back"
if wait_fastboot "$budget"; then
    say "back in fastboot after $((SECONDS - started)) s"
    python3 - "$RUN" "$((SECONDS - started))" <<'EOF'
import json, sys
run, back = sys.argv[1:]
info = json.load(open(f"{run}/run.json")); info["back_in_fastboot_s"] = int(back)
json.dump(info, open(f"{run}/run.json", "w"), indent=1)
EOF
    exit 0
fi
say "fastboot did not come back: the phone needs hands (Power + Volume Down about 10 s)"
exit 2
