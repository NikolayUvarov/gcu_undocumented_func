#!/usr/bin/env bash
# Runs U-Boot commands on the POCO C40 through U-Boot's own fastboot, with no hands, and keeps each one's console
# (100005-MOB-0042): from the stock fastboot a restart starts U-Boot from boot_a, whose own fastboot (vendor_boot_a's
# volume with a gadget word, as run-on-phone.sh --gadget N or --log writes it) takes `oem run:<command>`; `oem console`
# gives what it printed. Then `mind_fastboot` returns the phone to the stock fastboot.
#
# Usage: tools/jr510_uboot/uboot-session.sh [--uboot IMG] [--label TEXT] COMMAND...
#   --uboot IMG    write IMG (build.sh's uboot-jr510.img) to boot_a first
#   --label TEXT   a word for the run's directory
#   --vendor-boot IMG  write IMG to vendor_boot_a first (a volume whose gadget word starts U-Boot's own fastboot)
#   --stage FILE   send FILE to U-Boot's fastboot buffer (0xB0000000) before the commands (fastboot stage)
#   --step-timeout S  seconds a command may take (default 300). A command that takes longer most often means the
#                  phone restarted: the session then waits for the stock fastboot and fetches the log a warm reset
#                  kept (MIND-LOG, U-Boot's block: what a command put there with `mind_log keep`) into crash-log.txt
#   COMMAND        one U-Boot command line per argument, run in order (quote each)
# Holds ~/.local/share/mind-bench/poco/phone.lock (flock) throughout, as run-on-phone.sh does. Writes only boot_a, and
# only with --uboot; never set_active, never another partition. Each run leaves boot-console.txt, step-N.txt (the
# command and its console) and log in ~/.local/share/mind-bench/poco/runs/<UTC>-<label>/.
set -euo pipefail

FASTBOOT="${FASTBOOT:-/home/un/Android/platform-tools/fastboot}"
BENCH="$HOME/.local/share/mind-bench/poco"
LOCK="${MIND_POCO_LOCK:-$BENCH/phone.lock}"
BUSID="${MIND_POCO_BUSID:-}"
PHONE_ID="31ef:4ee0"  # the stock fastboot and U-Boot's own share it (100005-MOB-0031)

die() { echo "uboot-session: $*" >&2; exit 1; }
UBOOT=""; LABEL=session; STAGE=""; STEP_TIMEOUT=300; VBOOT=""
while (($#)); do
    case "$1" in
        --uboot) UBOOT="$(realpath "${2:?}")"; shift 2 ;;
        --label) LABEL="${2:?}"; shift 2 ;;
        --stage) STAGE="$(realpath "${2:?}")"; shift 2 ;;
        --vendor-boot) VBOOT="$(realpath "${2:?}")"; shift 2 ;;
        --step-timeout) STEP_TIMEOUT="${2:?}"; shift 2 ;;
        --) shift; break ;;
        -*) die "unknown option $1" ;;
        *) break ;;
    esac
done
(($#)) || die "no command (the usage is at the top of the script)"
[[ $LABEL =~ ^[A-Za-z0-9._-]+$ ]] || die "--label: letters, digits, . _ - only"
[[ -z $UBOOT || -f $UBOOT ]] || die "--uboot $UBOOT: no such file"
[[ -z $STAGE || -f $STAGE ]] || die "--stage $STAGE: no such file"
[[ -z $VBOOT || -f $VBOOT ]] || die "--vendor-boot $VBOOT: no such file"

RUN="$BENCH/runs/$(date -u +%Y%m%dT%H%M%SZ)-$LABEL"
mkdir -p "$RUN"
OUT_LOG="$RUN/log"
say() { echo "[$(date -u +%H:%M:%S)] $*" | tee -a "$OUT_LOG"; }
fb() { sudo -n "$FASTBOOT" "$@"; }
present() { [[ -n "$(fb devices 2>/dev/null)" ]]; }
var() { fb getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: //p" | head -1; }
attach() {
    local line busid
    line="$(powershell.exe -NoProfile -Command "usbipd list" 2>/dev/null | tr -d '\r' |
        awk -v b="$BUSID" -v id="$PHONE_ID" '$1 ~ /^[0-9]+-[0-9]+$/ && (b == "" ? $2 == id : $1 == b)' | head -1)" || return 1
    [[ -n $line && $line == *"$PHONE_ID"* ]] || return 1
    [[ $line == *Attached* ]] && return 0
    [[ $line == *"Not shared"* ]] && { echo "not shared with WSL: $line" >> "$OUT_LOG"; return 1; }
    busid="${line%% *}"
    powershell.exe -NoProfile -Command "usbipd attach --wsl --busid $busid" >> "$OUT_LOG" 2>&1 || return 1
}
# Waits for a fastboot whose product is $2 (frost: the stock bootloader; jr510: our U-Boot).
wait_fastboot() {
    local until=$((SECONDS + $1))
    while ((SECONDS < until)); do
        if present && [[ "$(var product)" == "$2" ]]; then return 0; fi
        attach || true
        sleep 3
    done
    return 1
}
wait_gone() {
    local until=$((SECONDS + $1))
    while ((SECONDS < until)); do present || return 0; sleep 2; done
    return 1
}
console() { fb oem console 2>&1 | tr -d '\r' | sed -n 's/^(bootloader) //p' || true; }

exec 9>"$LOCK"
say "waiting for the phone's lock"
flock -w 3600 9 || die "the phone's lock was not free within an hour"
say "lock taken"
wait_fastboot 60 frost || die "the phone is not in its stock fastboot: hands needed (Power + Volume Down about 10 s)"
[[ "$(var unlocked)" == yes && "$(var current-slot)" == a ]] || die "not the unlocked POCO C40 on slot a: nothing done"
if [[ -n $UBOOT ]]; then
    say "writing boot_a: $UBOOT ($(sha256sum "$UBOOT" | cut -c1-16)…)"
    fb flash boot_a "$UBOOT" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
fi
if [[ -n $VBOOT ]]; then
    say "writing vendor_boot_a: $VBOOT ($(sha256sum "$VBOOT" | cut -c1-16)…)"
    fb flash vendor_boot_a "$VBOOT" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
fi
say "restarting into U-Boot"
fb reboot 2>&1 | tr -d '\r' >> "$OUT_LOG"
wait_gone 90 || say "the phone did not leave fastboot within 90 s"
wait_fastboot 120 jr510 || die "U-Boot's own fastboot did not come within 120 s (is vendor_boot_a's gadget word set?)"
fb oem run:mind_usb keep 600 2>&1 | tr -d '\r' >> "$OUT_LOG"
console > "$RUN/boot-console.txt"
say "U-Boot's fastboot; its boot console in boot-console.txt"
if [[ -n $STAGE ]]; then
    say "staging $STAGE ($(stat -c %s "$STAGE") bytes, $(sha256sum "$STAGE" | cut -c1-16)…) at 0xB0000000"
    fb stage "$STAGE" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
fi
# After a restart in a command: the stock fastboot, then U-Boot's own one again, its staged MIND-LOG blocks, back.
fetch_crash_log() {
    say "step $n: the phone stopped answering (timeout or gone): waiting for the stock fastboot to fetch the kept log"
    wait_fastboot 300 frost || { say "the stock fastboot did not come back within 300 s: hands needed"; exit 2; }
    fb reboot 2>&1 | tr -d '\r' >> "$OUT_LOG"
    wait_gone 90 || true
    wait_fastboot 120 jr510 || { say "U-Boot's own fastboot did not come: no log"; exit 2; }
    fb oem run:mind_usb keep 120 2>&1 | tr -d '\r' >> "$OUT_LOG"
    fb oem run:mind_log stage 2>&1 | tr -d '\r' >> "$OUT_LOG"
    fb get_staged "$RUN/crash-log.txt" 2>&1 | tr -d '\r' >> "$OUT_LOG" || true
    say "the kept log: $RUN/crash-log.txt ($(wc -l < "$RUN/crash-log.txt" 2>/dev/null || echo 0) lines)"
    tail -n 40 "$RUN/crash-log.txt" 2>/dev/null | sed 's/^/  /' | tee -a "$OUT_LOG"
    fb oem run:mind_fastboot 2>&1 | tr -d '\r' >> "$OUT_LOG" || true
    wait_fastboot 120 frost && { say "back in the stock fastboot"; exit 3; }
    exit 2
}
n=0
for cmd in "$@"; do
    n=$((n + 1))
    say "step $n: $cmd"
    {
        echo "=== $cmd"
        timeout "$STEP_TIMEOUT" sudo -n "$FASTBOOT" oem "run:$cmd" 2>&1 | tr -d "\r"
        echo "=== status ${PIPESTATUS[0]}"
    } > "$RUN/step-$n.txt" || true
    grep -qE '^=== status 124|No such device' "$RUN/step-$n.txt" && fetch_crash_log
    { echo "=== console"; console; } >> "$RUN/step-$n.txt"
    grep -v '^$' "$RUN/step-$n.txt" | tail -n 60 | sed 's/^/  /' | tee -a "$OUT_LOG"
done
say "back to the stock fastboot"
fb oem run:mind_fastboot 2>&1 | tr -d '\r' >> "$OUT_LOG" || true
wait_fastboot 120 frost && { say "back in the stock fastboot"; exit 0; }
say "the stock fastboot did not come back within 120 s: hands needed (Power + Volume Down about 10 s)"
exit 2
