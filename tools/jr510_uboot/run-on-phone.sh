#!/usr/bin/env bash
# One run of MIND Core on the POCO C40 with no hands (100005-MOB-0029): the volume is built, written to vendor_boot_a
# over fastboot (or sent to U-Boot's own fastboot, into RAM only), the phone restarted, and the script waits for it to
# come back to the stock fastboot by itself.
#
# Usage: tools/jr510_uboot/run-on-phone.sh SOURCE [options]
#        tools/jr510_uboot/run-on-phone.sh --fetch-log [--label TEXT]   (the last run's log only, nothing written)
#   SOURCE              a tree with a built aarch64_root/ (./04_make_usb_image_aarch64.sh or 02_build.sh made it), a
#                       directory of the volume's files, or a MIND aarch64 disk image (.img)
#   --modem-handoff FILE  start the pinned modem in RAM before a --stage --host-seed Live ISO (100005-MOB-0041)
#   --wcn-input DIR    one private modem pair and two verified WLAN files for a passive Live survey
#   --card-radio-files DIR    enrolled touch card and MOB-0067 boot_a, send three release artifacts and continue
#   --card-touch DIR    already enrolled card and MOB-0066 boot_a, send only the verified Novatek files and continue
#   --card-inspect      read the dedicated MIND card prefix through U-Boot and return to stock fastboot
#   --card-provision BEFORE AFTER SHA256  replace only the checked MIND FAT on the test microSD
#   --card-snapshot IMG  copy the original FAT partition to a new private sparse image
#   --card-compare IMG  read and compare the entire boot partition with a reference image
#   --card-stay         remove the exact test timer before booting the card
#   --card-relay FILE   supervise the matching phone's USB Ethernet relay during --card-boot
#   --card-enroll EFI   personalize the dedicated, timer-free test card once in SD autoboot diagnostics
#   --card-boot EFI     one session from a provisioned test card, with fresh time and entropy
#   --host-seed        one fresh seed from this trusted PC for a staged ISO (100005-MOB-0049)
#   --effector-config FILE  opt into the pinned, token-free POCO Live agent (100005-MOB-0048)
#   --minutes N         MIND restarts after N minutes, into fastboot (default 10; 0: it stays, and coming back needs hands)
#   --autorun FILE      this autorun.msh instead of the restart (end it with `reboot -f` to come back by itself)
#   --mode iso|mbr      iso (default): a live boot from memory; mbr: a disk, so MIND looks for its volume on its disks
#   --sd                U-Boot powers and reads the microSD before MIND (the SD host then starts as U-Boot left it)
#   --usbhost           U-Boot starts USB host mode before MIND (an OTG adapter in the phone: hands)
#   --usbtest           U-Boot tries the USB host's variants before MIND, its parts A and B (100005-MOB-0044, hands)
#   --swap              write, but do not restart: the phone has one USB-C port, so the maintainer takes the PC's cable
#                       out, puts the OTG adapter in and restarts the phone himself (Power held about 10 s); the script
#                       holds the lock and waits up to --swap-minutes (default 90) for the phone to leave and come back
#                       to the stock fastboot, the cable back in (100005-MOB-0040). Not with --gadget, --log or --stage
#   --gadget N          U-Boot runs its own fastboot (product jr510) for N s before MIND; the script reads its console
#   --log               after the run, fetch MIND's log (100005-MOB-0031): the phone is restarted from the stock
#                       fastboot into U-Boot, whose own fastboot sends the MIND-LOG blocks a warm reset kept in the
#                       ramoops range (`fastboot get_staged`); it then returns to the stock fastboot. Implies
#                       --gadget 60 unless --gadget is given (attaching to WSL takes 10-20 s). The text lands in the run's directory as mind-log.txt,
#                       and what the RAM held from before the run (the last run's log) as previous-log.txt
#   --stage             write nothing: send the volume to U-Boot's own fastboot, which boots it from RAM (needs a
#                       vendor_boot_a written earlier with --gadget N)
#   --no-wm             no data/wm.conf in the volume (by default wm starts with the aquarium once the autorun ends,
#                       so only with --minutes 0 or an autorun that does not restart: 100005-MOB-0043)
#   --firmware          add the touch panel's proprietary firmware from proprietary/firmware/ (the image is then for
#                       this phone alone, never published; ramvol.py checks the files against their pins)
#   --uboot IMG         write IMG (build.sh's uboot-jr510.img) to boot_a first
#   --no-wait           do not wait for fastboot to come back
#   --timeout S         seconds to wait beyond the N minutes (default 240)
#   --label TEXT        a word for the run's directory
#   --build-only        build vendor_boot-mind.img and stop; the phone is not touched
# Every phone action holds ~/.local/share/mind-bench/poco/phone.lock (flock, up to an hour), as the phone's other
# agents do. Each run leaves its image, run.json and log in ~/.local/share/mind-bench/poco/runs/<UTC>-<label>/.
# Writes only boot_a (with --uboot) and vendor_boot_a; never set_active, never another partition.
set -euo pipefail
umask 077

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
FASTBOOT="${FASTBOOT:-/home/un/Android/platform-tools/fastboot}"
BENCH="$HOME/.local/share/mind-bench/poco"
LOCK="${MIND_POCO_LOCK:-$BENCH/phone.lock}"
# The phone's busid: MIND_POCO_BUSID, else the line with its USB IDs (busids change when LEG9 restarts).
BUSID="${MIND_POCO_BUSID:-}"
STOCK_ID="31ef:4ee0"  # the phone's bootloader in fastboot; the tablet on the same port is 0bb4:0c01
# Our U-Boot's own fastboot: the same IDs and serial number since 100005-MOB-0031, so Windows shares it with WSL as it
# does the stock one (18d1:4ee0 before, which needed an administrator's `usbipd bind`); `getvar product` tells them apart.
UBOOT_ID="31ef:4ee0"
UBOOT_BUF=B0000000    # CONFIG_FASTBOOT_BUF_ADDR

die() { echo "run-on-phone: $*" >&2; exit 1; }
[[ $# -ge 1 ]] || die "SOURCE missing (the usage is at the top of the script)"
SOURCE="$1"; shift
EFFECTOR_CONFIG=""
CHECK_CATALOG=""
CARD_MODE=""
FIRMWARE=()
CARD_RELAY=""
CARD_STAY=0
ROOT_EFI=""
HOST_SEED=0
MODEM_HANDOFF=
WCN_INPUT=
MINUTES=10; AUTORUN=""; MODE=iso; UBOOT=""; WAIT=1; EXTRA=240; LABEL=run; BUILD_ONLY=0
SD=0; USBHOST=0; GADGET=""; STAGE=0; LOG=0; FETCH_ONLY=0; NO_WM=0; LIVE_FIRMWARE=0; SWAP=0; SWAP_MINUTES=90
[[ $SOURCE == --fetch-log ]] && { FETCH_ONLY=1; LABEL=log; }
while (($#)); do
    case "$1" in
        --card-stay) CARD_STAY=1; shift ;;
        --card-relay) CARD_RELAY="$(realpath "${2:?}")"; shift 2 ;;
        --card-touch|--card-radio-files)
            [[ -z $CARD_MODE ]] || die "choose one card operation"
            FIRMWARE=("$(realpath "${2:?}")")
            CARD_MODE=touch
            if [[ $1 == --card-radio-files ]]; then CARD_MODE=release; FIRMWARE+=(--radio); fi
            shift 2 ;;
        --card-inspect) [[ -z $CARD_MODE ]] || die "choose one card operation"; CARD_MODE=inspect; shift ;;
        --card-provision)
            [[ -z $CARD_MODE ]] || die "choose one card operation"
            CARD_MODE=provision
            BEFORE="$(realpath "${2:?}")"; AFTER="$(realpath "${3:?}")"; SHA="${4:?}"
            [[ -f $BEFORE && -f $AFTER && $SHA =~ ^[a-f0-9]{64}$ ]] || die "need original card snapshot, candidate and its SHA-256"
            shift 4 ;;
        --card-snapshot) [[ -z $CARD_MODE ]] || die "choose one card operation"; CARD_MODE=snapshot; SNAPSHOT="$(realpath "${2:?}")"; shift 2 ;;
        --card-compare) [[ -z $CARD_MODE ]] || die "choose one card operation"; CARD_MODE=compare; REFERENCE="$(realpath "${2:?}")"; shift 2 ;;
        --card-enroll) [[ -z $CARD_MODE ]] || die "choose one card operation"; CARD_MODE=enroll; ROOT_EFI="$(realpath "${2:?}")"; shift 2 ;;
        --card-boot) [[ -z $CARD_MODE ]] || die "choose one card operation"; CARD_MODE=boot; ROOT_EFI="$(realpath "${2:?}")"; shift 2 ;;
        --check-catalog) CHECK_CATALOG="$(realpath "${2:?}")"; shift 2 ;;
        --effector-config) EFFECTOR_CONFIG="$(realpath "${2:?}")"; shift 2 ;;
        --minutes) MINUTES="${2:?}"; shift 2 ;;
        --autorun) AUTORUN="$(realpath "${2:?}")"; shift 2 ;;
        --mode) MODE="${2:?}"; shift 2 ;;
        --sd) SD=1; shift ;;
        --usbhost) USBHOST=1; shift ;;
        --no-wm) NO_WM=1; shift ;;
        --firmware) LIVE_FIRMWARE=1; shift ;;
        --usbtest) USBHOST=2; shift ;;
        --swap) SWAP=1; shift ;;
        --swap-minutes) SWAP_MINUTES="${2:?}"; shift 2 ;;
        --gadget) GADGET="${2:?}"; shift 2 ;;
        --log) LOG=1; shift ;;
        --host-seed) HOST_SEED=1; shift ;;
        --wcn-input) WCN_INPUT="$(realpath "${2:?}")"; shift 2 ;;
        --modem-handoff) MODEM_HANDOFF="$(realpath "${2:?}")"; shift 2 ;;
        --stage) STAGE=1; shift ;;
        --uboot) UBOOT="$(realpath "${2:?}")"; shift 2 ;;
        --no-wait) WAIT=0; shift ;;
        --timeout) EXTRA="${2:?}"; shift 2 ;;
        --label) LABEL="${2:?}"; shift 2 ;;
        --build-only) BUILD_ONLY=1; shift ;;
        *) die "unknown option $1" ;;
    esac
done
if [[ -n $WCN_INPUT ]]; then
    [[ -n $MODEM_HANDOFF && -d $WCN_INPUT && -z $AUTORUN ]] && ((MINUTES > 0)) ||
        die "--wcn-input requires --modem-handoff and timed return"
fi
if ((CARD_STAY)) && [[ $CARD_MODE != boot ]]; then die "--card-stay requires --card-boot"; fi
if [[ -n $CARD_RELAY ]]; then
    [[ $CARD_MODE == boot && $WAIT == 1 && -f $CARD_RELAY && -x $CARD_RELAY && $EUID != 0 ]] ||
        die "--card-relay requires an executable, unprivileged user and a monitored --card-boot"
fi
if [[ -n $CARD_MODE ]]; then
    (( !STAGE && !FETCH_ONLY && !LOG && !HOST_SEED && !SWAP && !BUILD_ONLY && !USBHOST && !SD && !NO_WM && !LIVE_FIRMWARE )) &&
        [[ -z $MODEM_HANDOFF$AUTORUN$EFFECTOR_CONFIG$CHECK_CATALOG$GADGET$UBOOT && $MODE = iso ]] ||
        die "card mode is exclusive and never flashes internal storage"
    if [[ $CARD_MODE == boot || $CARD_MODE == enroll ]]; then
        [[ -f $ROOT_EFI ]] || die "missing card loader"
    fi
    if ((${#FIRMWARE[@]})); then
        python3 -IB "$HERE/touch_files.py" "${FIRMWARE[@]}" || die "missing verified firmware"
    fi
    GADGET=60
    MINUTES=20
fi
if [[ -n $MODEM_HANDOFF ]]; then
    ((HOST_SEED && STAGE && LOG && !USBHOST && !SWAP)) || die "--modem-handoff requires --stage --host-seed --log on the PC cable"
    [[ -f $MODEM_HANDOFF && $(sha256sum "$MODEM_HANDOFF" | cut -d' ' -f1) == f8c793bd685c25b318010365d75e4ccfb998d205d8e384db7a27b4d94a14a8f1 ]] ||
        die "--modem-handoff expects the pinned V13.0.17.0 two-TA and modem pack only"
fi
if ((HOST_SEED)) && { ((!STAGE || FETCH_ONLY || BUILD_ONLY)) || [[ $MODE != iso ]]; }; then
    die "--host-seed requires --stage and a Live ISO"
fi
[[ $LABEL =~ ^[A-Za-z0-9._-]+$ ]] || die "--label: letters, digits, . _ - only"
((LOG)) && [[ -z $GADGET ]] && GADGET=60
GADGET="${GADGET:-0}"
[[ $GADGET =~ ^[0-9]+$ ]] || die "--gadget: seconds"
((LOG && GADGET == 0)) && die "--log needs U-Boot's own fastboot: --gadget N with N > 0"
[[ -z $UBOOT || -f $UBOOT ]] || die "--uboot $UBOOT: no such file"
# With the adapter in the PC's place no fastboot is reached before MIND: U-Boot's own one would wait for nothing.
((SWAP && (LOG || STAGE || GADGET > 0))) && die "--swap: not with --gadget, --log or --stage (the PC's cable is out)"

RUN="$BENCH/runs/$(date -u +%Y%m%dT%H%M%SZ)-$LABEL"
mkdir -p "$BENCH/runs"
mkdir "$RUN" || die "run directory already exists"
OUT_LOG="$RUN/log"
say() { echo "[$(date -u +%H:%M:%S)] $*" | tee -a "$OUT_LOG"; }

if [[ -n $CARD_MODE ]]; then
    printf '{"card_mode":"%s"}\n' "$CARD_MODE" > "$RUN/vendor_boot-mind.json"
elif ((FETCH_ONLY)); then
    echo '{"fetch_only": 1}' > "$RUN/vendor_boot-mind.json"
else
say "building the volume from $SOURCE"
args=("$SOURCE" --out "$RUN/vendor_boot-mind.img" --minutes "$MINUTES" --mode "$MODE" --gadget "$GADGET")
[[ -n $CHECK_CATALOG ]] && args+=(--check-catalog "$CHECK_CATALOG")
[[ -n $EFFECTOR_CONFIG ]] && args+=(--effector-config "$EFFECTOR_CONFIG")
if ((STAGE && HOST_SEED)) && [[ -n $EFFECTOR_CONFIG ]]; then args+=(--bench-utc); fi
[[ -n $AUTORUN ]] && args+=(--autorun "$AUTORUN")
((SD)) && args+=(--sd)
((USBHOST == 1)) && args+=(--usbhost)
((USBHOST == 2)) && args+=(--usbtest)
((NO_WM)) && args+=(--no-wm)
((LIVE_FIRMWARE)) && args+=(--firmware)
python3 "$HERE/ramvol.py" "${args[@]}" | tee -a "$OUT_LOG"
if ((BUILD_ONLY)); then say "built: $RUN/vendor_boot-mind.img and $RUN/vendor_boot-mind.vol"; exit 0; fi
fi

panel_serial=""
panel_device() {
    local devices
    devices="$(sudo -n "$FASTBOOT" devices 2>/dev/null)" || return 1
    [[ ${devices%$'\r'} =~ ^([a-zA-Z0-9]{1,31})[[:blank:]]+(fastboot|Android[[:blank:]]Fastboot)[[:blank:]]*$ ]] || return 1
    printf '%s' "${BASH_REMATCH[1]}"
}
fb() {
    if [[ ${#FIRMWARE[@]} != 0 && $1 != devices ]]; then
        local device
        device="$(panel_device)" || return 1
        [[ -z $panel_serial || $panel_serial == "$device" ]] || return 1
        sudo -n "$FASTBOOT" -s "$device" "$@"
    else
        sudo -n "$FASTBOOT" "$@"
    fi
}
present() { [[ -n "$(fb devices 2>/dev/null)" ]]; }
var() { fb getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: //p" | head -1; }
# The phone's line in usbipd's list: attached to WSL when it is the phone's stock or U-Boot fastboot, never otherwise.
LAST_LINE=""
attach() {
    local line
    if [[ -n $BUSID ]]; then
        line="$(powershell.exe -NoProfile -Command "usbipd list" 2>/dev/null | tr -d '\r' | awk -v b="$BUSID" '$1 == b')" || return 1
    else
        line="$(powershell.exe -NoProfile -Command "usbipd list" 2>/dev/null | tr -d '\r' | awk -v s="$STOCK_ID" -v u="$UBOOT_ID" '$1 ~ /^[0-9]+-[0-9]+$/ && ($2 == s || $2 == u)' | head -1)" || return 1
    fi
    if [[ $line != "$LAST_LINE" ]]; then echo "[$(date -u +%H:%M:%S)] usbipd: ${line:-no line of the phone}" >> "$OUT_LOG"; LAST_LINE="$line"; fi
    [[ -n $line ]] || return 1
    local busid="${line%% *}"
    if [[ $line != *"$STOCK_ID"* && $line != *"$UBOOT_ID"* ]]; then
        echo "busid $busid is neither fastboot of the phone: $line" >> "$OUT_LOG"
        return 1
    fi
    [[ $line == *Attached* ]] && return 0
    if [[ $line == *"Not shared"* ]]; then
        echo "busid $busid is not shared with WSL: an administrator's 'usbipd bind --busid $busid' is needed: $line" >> "$OUT_LOG"
        return 1
    fi
    powershell.exe -NoProfile -Command "usbipd attach --wsl --busid $busid" >> "$OUT_LOG" 2>&1 || return 1
}
# Waits for a fastboot whose product is $2 (frost: the stock bootloader; jr510: our U-Boot).
wait_fastboot() {
    local until=$((SECONDS + $1))
    while ((SECONDS < until)); do
        if present; then
            local product; product="$(var product)" || product=""
            [[ $product == "$2" ]] && return 0
            [[ $product != "${SEEN_PRODUCT:-}" ]] && echo "[$(date -u +%H:%M:%S)] fastboot answers, product '$product', not $2" >> "$OUT_LOG"
            SEEN_PRODUCT="$product"
        fi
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
record() {
    python3 - "$RUN" "$@" <<'EOF'
import json, sys, time
run, *pairs = sys.argv[1:]
path = f"{run}/run.json"
try:
    info = json.load(open(path))
except OSError:
    info = json.load(open(f"{run}/vendor_boot-mind.json"))
    info["started_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
for pair in pairs:
    key, value = pair.split("=", 1)
    info[key] = int(value) if value.isdigit() else value
json.dump(info, open(path, "w"), indent=1)
EOF
}
# U-Boot's console as `oem console` gives it, one line per INFO.
uboot_console() { fb oem console 2>&1 | tr -d '\r' | sed -n 's/^(bootloader) //p' > "$RUN/uboot-console.txt" || true; }

exec 9>"$LOCK"
say "waiting for the phone's lock"
flock -w 3600 9 || die "the phone's lock was not free within an hour"
say "lock taken; looking for the phone's fastboot (busid ${BUSID:-by its IDs})"
wait_fastboot 60 frost || die "the phone is not in its fastboot. It needs hands: hold Power + Volume Down about 10 s, then run again"
if ((${#FIRMWARE[@]})); then
    panel_serial="$(panel_device)" || die "expected exactly one stock handset"
    [[ $(var product) == frost ]] || die "unexpected stock handset"
fi
unlocked="$(var unlocked)"; slot="$(var current-slot)"
say "fastboot: product frost, unlocked $unlocked, current slot $slot"
[[ $unlocked == yes && $slot == a ]] || die "not the unlocked POCO C40 on slot a: nothing written"

# MIND's log of the last run (100005-MOB-0031): from the stock fastboot a plain restart starts U-Boot, whose own
# fastboot stages the MIND-LOG blocks the warm resets kept; then `mind_fastboot` returns the phone to the stock one.
fetch_log() {
    local text="$RUN/unverified-log.txt" status
    say "the log: restarting into U-Boot to fetch it"
    fb reboot 2>&1 | tr -d '\r' >> "$OUT_LOG"
    wait_gone 90 || say "the phone did not leave fastboot within 90 s"
    if ! wait_fastboot 120 jr510; then
        say "U-Boot's own fastboot did not come within 120 s: no log (is vendor_boot_a's gadget word set?)"
        return 1
    fi
    if ! fb oem run:mind_usb keep 120 >> "$OUT_LOG" 2>&1 ||
       ! fb oem run:mind_log stage >> "$OUT_LOG" 2>&1 ||
       ! fb get_staged "$text" >> "$OUT_LOG" 2>&1 || [[ ! -s $text ]]; then
        say "no complete log from U-Boot"
        status=missing
    elif ((FETCH_ONLY)); then
        status=unbound
    else
        status="$(python3 -B "$HERE/log_identity.py" "$RUN")" || status=malformed
    fi
    uboot_console
    say "back to the stock fastboot"
    fb oem run:mind_fastboot 2>&1 | tr -d '\r' >> "$OUT_LOG" || true
    case "$status" in
        volume-match)
            mv "$text" "$RUN/mind-log.txt" || return 1
            record "mind_log=$RUN/mind-log.txt" "log_status=$status" || return 1
            say "retained log matches the volume in $RUN/mind-log.txt" ;;
        unbound)
            record "unbound_log=$text" "log_status=$status" || return 1
            say "standalone fetch saved in $text without a volume check" ;;
        *)
            record "log_status=$status" || return 1
            say "no verified log for this volume ($status)"
            return 1 ;;
    esac
}

if ((FETCH_ONLY)); then
    started=$SECONDS
    result=0
    fetch_log || result=3
    wait_fastboot $((MINUTES * 60 + EXTRA)) frost && say "back in the stock fastboot" && exit "$result"
    say "the stock fastboot did not come back: hands needed (Power + Volume Down about 10 s)"
    exit 2
fi

if [[ -n $UBOOT ]]; then
    say "writing boot_a: $UBOOT ($(sha256sum "$UBOOT" | cut -c1-16)…)"
    fb flash boot_a "$UBOOT" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
fi
if [[ -n $CARD_MODE ]]; then
    say "card $CARD_MODE: leaving internal flash untouched"
elif ((STAGE)); then
    say "nothing written to vendor_boot_a: the volume goes to U-Boot's own fastboot"
else
    say "writing vendor_boot_a: $(sha256sum "$RUN/vendor_boot-mind.img" | cut -c1-16)…"
    fb flash vendor_boot_a "$RUN/vendor_boot-mind.img" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
fi
if ((SWAP)); then
    record "minutes=$MINUTES" "uboot=${UBOOT:-}" "stage=0" "swap=1"
    say "written; NOT restarted. Hands: take the PC's cable out, put the OTG adapter in, hold Power about 10 s to restart"
    say "waiting up to $SWAP_MINUTES min for the phone to leave fastboot and come back to it (the cable back in)"
    wait_gone $((SWAP_MINUTES * 60)) || die "the phone never left fastboot within $SWAP_MINUTES min"
    started=$SECONDS
    say "the phone left fastboot: the run is on"
    if wait_fastboot $((SWAP_MINUTES * 60)) frost; then
        say "back in the stock fastboot after $((SECONDS - started)) s"
        record "back_in_fastboot_s=$((SECONDS - started))"
        exit 0
    fi
    say "the stock fastboot did not come back within $SWAP_MINUTES min: hands needed (Power + Volume Down about 10 s, the cable in)"
    exit 2
fi
if ((${#FIRMWARE[@]})); then
    serial="$(var serialno || true)"
    [[ -z $serial || $panel_serial == "$serial" ]] || die "inconsistent stock handset identity"
fi
say "restarting"
fb reboot 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
started=$SECONDS
record "minutes=$MINUTES" "uboot=${UBOOT:-}" "stage=$STAGE"
if ((${#FIRMWARE[@]})); then
    wait_fastboot 120 jr510 || die "no firmware window, check current firmware and SD boot"
    [[ $(panel_device) == "$panel_serial" ]] || die "not the matching JR510 firmware session"
    printf '%s' "$panel_serial" | python3 -IB "$HERE/touch_files.py" "${FIRMWARE[@]}" --send "$FASTBOOT" ||
        die "firmware transfer refused"
    say "verified the firmware files on the card and requested continuation into MIND"
    exit 0
fi
wait_gone 90 || say "the phone did not leave fastboot within 90 s"

if ((STAGE || GADGET)); then
    say "waiting for U-Boot's own fastboot ($UBOOT_ID, product jr510)"
    if wait_fastboot 120 jr510; then
        say "U-Boot's fastboot after $((SECONDS - started)) s; its console in uboot-console.txt"
        record "uboot_fastboot_s=$((SECONDS - started))"
        uboot_console
        if [[ -n $CARD_MODE ]]; then
            if [[ -n $CARD_RELAY ]]; then
                handset="$(var serialno)"
                [[ $handset =~ ^[a-zA-Z0-9]{1,64}$ ]] || die "no usable JR510 serial for card relay"
            fi
            card_args=("$FASTBOOT")
            [[ $CARD_MODE == boot ]] && card_args+=(--boot "$ROOT_EFI")
            [[ $CARD_MODE == enroll ]] && card_args+=(--enroll "$ROOT_EFI")
            ((CARD_STAY)) && card_args+=(--stay)
            [[ $CARD_MODE == provision ]] && card_args+=(--provision "$BEFORE" "$AFTER" "$SHA")
            [[ $CARD_MODE == snapshot ]] && card_args+=(--snapshot "$SNAPSHOT")
            [[ $CARD_MODE == compare ]] && card_args+=(--compare "$REFERENCE")
            card_result=0
            python3 -B "$HERE/sd_session.py" "${card_args[@]}" 2>&1 | tee -a "$OUT_LOG" || card_result=1
            if [[ $CARD_MODE != boot || $card_result != 0 ]]; then
                fb oem run:mind_fastboot >> "$OUT_LOG" 2>&1 || true
                wait_fastboot 120 frost || exit 2
                say "back in stock fastboot after card inspection"
                exit "$card_result"
            fi
        fi
        if ((LOG)); then
            # What the warm resets kept from before this run: the last run's log, if any (100005-MOB-0031).
            fb oem run:mind_log stage 2>&1 | tr -d '\r' >> "$OUT_LOG" || true
            if fb get_staged "$RUN/previous-log.txt" >> "$OUT_LOG" 2>&1 && [[ -s $RUN/previous-log.txt ]]; then
                say "the log kept from before this run: $RUN/previous-log.txt ($(wc -l < "$RUN/previous-log.txt") lines)"
            else
                rm -f "$RUN/previous-log.txt"
                say "no log kept from before this run"
            fi
        fi
        if ((STAGE)); then
            vol="$RUN/vendor_boot-mind.vol"
            size=$(printf '%X' "$(stat -c %s "$vol")")
            fb oem run:mind_usb keep 600 2>&1 | tr -d '\r' >> "$OUT_LOG"
            # Staging skips the vendor header and its mind_pre step.
            if ((SD)); then
                say "initializing the microSD before the staged volume"
                if ! fb oem run:mind_sd >> "$OUT_LOG" 2>&1 ||
                   ! fb oem run:mmc dev 0 >> "$OUT_LOG" 2>&1; then
                    fb oem run:mind_fastboot >> "$OUT_LOG" 2>&1 || true
                    die "microSD initialization failed, no volume sent"
                fi
                record "staged_sd=1"
            fi
            if [[ -n $MODEM_HANDOFF ]]; then
                say "authenticating the modem before the staged Live ISO"
                if ! fb stage "$MODEM_HANDOFF" >> "$OUT_LOG" 2>&1 ||
                   ! fb oem board:live-modem >> "$OUT_LOG" 2>&1; then
                    fb oem run:mind_fastboot >> "$OUT_LOG" 2>&1 || true
                    die "modem handoff refused, no ISO sent"
                fi
                record "modem_authenticated=1"
                if [[ -n $WCN_INPUT ]] && ! python3 -B "$HERE/wcn_input.py" "$WCN_INPUT" "$FASTBOOT" >> "$OUT_LOG" 2>&1; then
                    fb oem run:mind_fastboot >> "$OUT_LOG" 2>&1 || true
                    die "WCN input refused, no ISO sent"
                fi
            fi
            if ((HOST_SEED)); then
                say "one fresh seed from the trusted USB bench for this Live ISO"
                if ! python3 -B "$HERE/live_seed.py" "$vol" "$FASTBOOT" >> "$OUT_LOG" 2>&1; then
                    fb oem run:mind_fastboot >> "$OUT_LOG" 2>&1 || true
                    die "seed handoff failed, no ISO sent"
                fi
            fi
            fb stage "$vol" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
            fb oem run:setenv mind_next "$UBOOT_BUF $size" 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
        fi
        fb continue 2>&1 | tr -d '\r' | tee -a "$OUT_LOG"
    else
        [[ -z $CARD_MODE ]] || die "U-Boot did not appear for the card session"
        ((STAGE)) && die "U-Boot's own fastboot did not come: the volume was not sent (is vendor_boot_a's gadget word set?)"
        say "U-Boot's own fastboot did not come within 120 s; MIND starts from vendor_boot_a"
    fi
fi

if ((WAIT == 0)) || { ((MINUTES == 0)) && [[ -z $AUTORUN ]]; }; then
    say "not waiting: MIND stays until it restarts (hands: hold Power + Volume Down about 10 s)"
    exit 0
fi
budget=$((MINUTES * 60 + EXTRA))
if [[ -n $CARD_RELAY ]]; then
    runner=()
    if ! id -nG | tr ' ' '\n' | grep -qx dialout; then
        runner=(sudo -n setpriv --reuid="$EUID" --regid="$(id -g)" --groups="$(getent group dialout | cut -d: -f3)" --no-new-privs)
    fi
    "${runner[@]}" python3 -IB "$HERE/sd_relay.py" "$CARD_RELAY" "$budget" <<<"$handset" 9>&- >>"$RUN/relay.log" 2>&1 &
    relay_pid=$!
    trap 'kill "$relay_pid" 2>/dev/null || true; wait "$relay_pid" 2>/dev/null || true' EXIT
fi
say "waiting up to $budget s for the stock fastboot to come back"
if wait_fastboot "$budget" frost; then
    say "back in fastboot after $((SECONDS - started)) s"
    record "back_in_fastboot_s=$((SECONDS - started))"
    if ((LOG)); then
        result=0
        fetch_log || result=3
        if ! wait_fastboot "$budget" frost; then
            say "the stock fastboot did not come back after the log: hands needed (Power + Volume Down about 10 s)"
            exit 2
        fi
        say "back in the stock fastboot after the log"
        exit "$result"
    fi
    exit 0
fi
say "fastboot did not come back: the phone needs hands (Power + Volume Down about 10 s)"
exit 2
