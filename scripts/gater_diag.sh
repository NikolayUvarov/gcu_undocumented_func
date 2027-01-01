#!/usr/bin/env bash
# Looks a gate machine over, and loads it for an hour when asked (docs/effector-new-machine.md, section 6; 000-KRN-0485).
# It does what the user who runs it may: root sees everything; anyone else is told before and after what stays unseen, and
# the command that shows it. It changes no setting. One file, which needs no clone.
#
#   bash gater_diag.sh                     looks: less than a minute, loads nothing
#   bash gater_diag.sh --load [MINUTES]    looks, loads the processors, the memory and the system disk (60 minutes), and
#                                          looks again. As root in a systemd unit, so the terminal may be closed; as another
#                                          user in the foreground. It writes about 200 GB to the disk. Not beside a gate
#   sudo bash gater_diag.sh --stop         ends root's load before its time
#
# The report: /var/log/mind-gater/report.txt of root's, ~/gater-diag/report.txt of another user's. Its last line:
# GATER_DIAG_OK, GATER_DIAG_OK_BUT_UNSEEN (nothing wrong, but not everything could be seen) or GATER_DIAG_FAILED.
# Packages are gater_addon.sh's matter. stress-ng is needed for the load, smartmontools for the disk's counts.
set -uo pipefail
export LC_ALL=C
UNIT=mind-gater-diag
root=$(($(id -u) == 0))
if ((root)); then OUT=/var/log/mind-gater; else OUT=$HOME/gater-diag; fi
REPORT=$OUT/report.txt
# What the kernel says of failing hardware. A port without a disk says "link down" at every start: not among them.
KERNEL='\[Hardware Error\]|Machine check|ata[0-9.]+: (exception|failed command|(hard|soft) resetting link|COMRESET failed)|nvme.*(I/O.*timeout|resetting controller|controller is down)|I/O error|EXT4-fs error|segfault|Oops|BUG:|(soft|hard) lockup|rcu.*stall|Out of memory|temperature above threshold'

mode=look minutes=60
case ${1:-} in
    '') ;;
    --load) mode=load; minutes=${2:-60} ;;
    --stop) ((root)) || { echo "Run as root: sudo bash $0 --stop" >&2; exit 1; }; systemctl stop "$UNIT"; echo "Stopped: no verdict"; exit 0 ;;
    *) sed -n '2,17p' "$0" >&2; exit 64 ;;
esac
[[ $minutes =~ ^[1-9][0-9]*$ ]] || { sed -n '2,17p' "$0" >&2; exit 64; }

disk=$(lsblk -nslo NAME,TYPE "$(findmnt -no SOURCE /)" 2>/dev/null | awk '$2 == "disk" {print $1; exit}')
smart() { command -v smartctl >/dev/null && ((root)) && smartctl -i "/dev/$disk" >/dev/null 2>&1; }
# The host test of the 16550 ends child processes by a fault on purpose (tests/console16550_host.rs).
faults() { grep -E "$KERNEL" | grep -v ' in console16550-tests\['; }
kernel_log() { [[ -n $(journalctl -k -n 1 -q --no-pager 2>/dev/null) ]]; }

if [[ $mode == load && ${MIND_DIAG_INSIDE:-} != 1 ]]; then
    command -v stress-ng >/dev/null || { echo "No stress-ng here: the administrator runs gater_addon.sh first" >&2; exit 2; }
    if pgrep -u gater 'qemu-system|rustc|cargo' >/dev/null; then echo "gater's builds or tests run here now: load it when they have ended" >&2; exit 3; fi
    if ((root)); then
        text=$(mktemp /run/mind-gater-diag.XXXXXX) && cat "$0" >"$text" || exit 1
        systemctl reset-failed "$UNIT" 2>/dev/null
        systemd-run --quiet --collect --unit="$UNIT" --setenv=MIND_DIAG_INSIDE=1 bash "$text" --load "$minutes" || { rm -f "$text"; exit 1; }
        echo "Started for $minutes minutes. The report: $REPORT (its last line is the verdict). To stop: sudo bash $0 --stop"
        exit 0
    fi
fi
[[ $0 == /run/mind-gater-diag.* ]] && rm -f "$0"

mkdir -p "$OUT" && cd "$OUT" || exit 1 # stress-ng wants a directory it can write in
: >"$REPORT"; chmod 755 "$OUT"; chmod 644 "$REPORT"
wrong=() unseen=()
say() { echo "$*" | tee -a "$REPORT"; }
bad() { wrong+=("$1"); }
good() { say "  ok: $1"; }
hide() { unseen+=("$1"); }

# --- What this user cannot see, said before anything is done ------------------------------------------------------------
limits() {
    unseen=()
    smart || hide "the disk's SMART counts and health$( ((root)) && echo " (smartctl does not read $disk)")"
    kernel_log || hide "the kernel's log: errors of the disk, the memory and the processor"
    ((root)) || hide "crash records of earlier starts, and the units of other users"
    ((${#unseen[@]})) || return 0
    say "$1 as $(id -un), NOT SEEN:"
    for item in "${unseen[@]}"; do say "  - $item"; done
}
say "$(hostname), $(. /etc/os-release; echo "$PRETTY_NAME"), Linux $(uname -r); $(date '+%F %T'), as $(id -un)"
limits "Before:"

# --- The look -----------------------------------------------------------------------------------------------------------
# "DEGREES SENSOR" of the hottest of the processor (cpu) or of everything else (board), whose voltage regulators may be
# hotter than the processor (88 C on un-i9 under a build, with its cores at 64).
hottest() {
    local sensor name value
    for sensor in /sys/class/hwmon/hwmon*/temp*_input; do
        name=$(cat "${sensor%/*}/name" 2>/dev/null); value=$(cat "$sensor" 2>/dev/null)
        [[ $name =~ ^(coretemp|k10temp|zenpower|cpu_thermal)$ ]] && [[ $1 == board ]] && continue
        [[ $name =~ ^(coretemp|k10temp|zenpower|cpu_thermal)$ ]] || [[ $1 == board ]] || continue
        [[ $value =~ ^[0-9]+$ ]] && ((value < 130000)) && echo "$((value / 1000)) $name $(cat "${sensor%_input}_label" 2>/dev/null || basename "${sensor%_input}")"
    done | sort -rn | head -1
}
degrees() { local at; at=$(hottest "$1"); echo "${at%% *}"; }
throttles() { cat /sys/devices/system/cpu/cpu*/thermal_throttle/*_throttle_count 2>/dev/null | awk '{sum += $1} END {print sum + 0}'; }
# Requests the disk did not answer in time (30 s), as the kernel counts them. Its count of refused ones says nothing:
# hundreds on every disk, healthy ones too, as smartd asks for what they do not have.
late() { printf '%d' "$(cat "/sys/block/$disk/device/iotmo_cnt" 2>/dev/null || echo 0)"; }
# The counts that tell of a disk, its cable or its power: ATA's by their numbers, NVMe's by name.
counts() { smart && smartctl -A "/dev/$disk" | awk '$1 ~ /^(5|12|187|188|197|198|199)$/ {print $2 "=" $10} /^(Media and Data Integrity Errors|Unsafe Shutdowns|Power Cycles|Critical Warning)/ {gsub(/ /, "_", $0); sub(/:_*/, "="); print}'; }
failing() { counts | grep -E '^(Reallocated_Sector_Ct|Reported_Uncorrect|Current_Pending_Sector|Offline_Uncorrectable|Media_and_Data_Integrity_Errors|Critical_Warning)=' | grep -vE '=(0|0x00)$' | tr '\n' ' '; }

look() {
    local value name memory
    say "The machine: $(lscpu | sed -n 's/^Model name: *//p'), $(nproc) threads, $(awk '/^MemTotal/ {print int($2 / 1048576 + .5)}' /proc/meminfo) GB, $disk $(lsblk -dno MODEL,SIZE "/dev/$disk" 2>/dev/null | xargs), $(uptime -p)"
    [[ $(systemd-detect-virt 2>/dev/null) == none ]] && good "the system runs on the machine itself" || bad "a virtual machine or a container ($(systemd-detect-virt 2>/dev/null)): the guest's clock is not the host's"
    memory=$(awk '/^MemTotal/ {print int($2 / 1048576 + .5)}' /proc/meminfo)
    ((memory >= 30)) && good "$memory GB of memory" || say "  note: $memory GB of memory, 32 wanted: one lane at most"
    [[ $(cat "/sys/block/$disk/queue/rotational" 2>/dev/null) == 0 ]] && good "the system disk is an SSD" || say "  note: the system lies on a hard disk: builds are slow"
    value=$(df --output=avail -BG /home | tail -1 | tr -dc 0-9); ((value >= 60)) && good "$value GB free for /home" || bad "$value GB free for /home, 60 wanted for a lane"
    [[ $(findmnt -no FSTYPE /tmp) == tmpfs ]] && say "  note: /tmp is in memory: the gate keeps its TMPDIR in the home"
    # The user and its agent.
    if id gater >/dev/null 2>&1; then
        [[ " $(id -nG gater) " == *" kvm "* ]] && good "gater is in the group kvm" || bad "gater is not in the group kvm"
        [[ " $(id -nG gater) " =~ \ (sudo|adm|docker|libvirt|root)\  ]] && bad "gater is in a group with rights it must not have: $(id -nG gater)"
        [[ $(loginctl show-user gater -p Linger --value 2>/dev/null) == yes ]] && good "gater's services run without a login" || bad "no lingering for gater: its agent ends with the last login"
        if ((root)); then value=$(systemctl --user -M gater@ is-active ConfigAgent 2>/dev/null); elif [[ $(id -un) == gater ]]; then value=$(systemctl --user is-active ConfigAgent 2>/dev/null); else value=active; fi
        [[ $value == active ]] && good "Effector's agent runs" || bad "Effector's agent: ${value:-no answer}"
    else bad "no user gater"; fi
    # Never asleep, never restarted by itself, on time.
    value=; for name in sleep suspend hibernate hybrid-sleep; do [[ $(systemctl is-enabled $name.target 2>/dev/null) == masked ]] || value+="$name.target "; done
    [[ -z $value ]] && good "it cannot fall asleep" || bad "it can fall asleep: sudo systemctl mask $value"
    [[ $(apt-config dump Unattended-Upgrade::Automatic-Reboot 2>/dev/null) == *'"true"'* ]] && bad "updates may restart it: Unattended-Upgrade::Automatic-Reboot is true" || good "updates do not restart it"
    [[ $(timedatectl show -p NTPSynchronized --value 2>/dev/null) == yes ]] && good "its clock is set by the network" || bad "its clock is not synchronized"
    name=$(ip route show default 2>/dev/null | sed -n 's/.* dev \([^ ]*\).*/\1/p' | head -1)
    [[ -n $name && -d /sys/class/net/$name/wireless ]] && bad "its network is by radio ($name)" || good "its network is wired (${name:-?}, $(cat "/sys/class/net/$name/speed" 2>/dev/null || echo '?') Mb/s)"
    # The hardware's own words.
    say "  the hottest now: the processor $(hottest cpu), the board $(hottest board); the processor slowed itself down for its heat $(throttles) times since the start"
    (($(degrees cpu)+0 < 90)) || say "  note: hot: the cooler, its paste and its dust want a look before the load"
    value=$(late); ((value < 5)) && good "$disk answered in time ($value late requests since the start)" || bad "$disk did not answer in time $value times since the start: its cable, its power or the disk itself"
    if smart; then
        smartctl -H "/dev/$disk" | grep -qE 'PASSED|OK' && good "SMART: healthy" || bad "SMART: $disk says that it fails"
        value=$(failing); [[ -z $value ]] && good "SMART: no bad sector" || bad "SMART: $value"
        say "  SMART's counts: $(counts | tr '\n' ' ')"
    fi
    if kernel_log; then
        value=$(journalctl -k -q --no-pager | faults | tail -8)
        [[ -z $value ]] && good "the kernel's log since the start: no fault" || bad "the kernel's log since the start: $value"
        # How the start before this one ended: a machine that hung or lost its power says nothing of it.
        if value=$(journalctl -b -1 -q --no-pager -n 400 -o short-iso 2>/dev/null) && [[ -n $value ]]; then
            if grep -qE 'Reached target.*(Power.?Off|Reboot|Shutdown|Halt)|systemd-shutdown|Journal stopped|Shutting down' <<<"$value"; then good "the start before this one ended with a shutdown"
            else bad "the start before this one ended without a shutdown (it hung, or its power went); its last lines:"$'\n'"$(tail -4 <<<"$value" | cut -c1-200)"; fi
            grep -qE 'PM: suspend entry|Suspending system' <<<"$value" && bad "it fell asleep before that"
        fi
    fi
    if ((root)); then
        value=$(find /sys/fs/pstore /var/lib/systemd/pstore -type f 2>/dev/null | head -5 | tr '\n' ' ')
        [[ -z $value ]] && good "no crash record of an earlier start" || bad "crash records: $value"
    fi
}
look

# Whether FILE reads as SOURCE past the cache, so from the disk itself. Python's, as Ubuntu 26.04's own dd (uutils 0.10)
# cannot read so: "IO error: Invalid input".
on_the_disk() {
    python3 - "$1" "$2" <<'PY'
import mmap, os, sys
disk, part = os.open(sys.argv[1], os.O_RDONLY | os.O_DIRECT), mmap.mmap(-1, 4 << 20)
with open(sys.argv[2], "rb") as source:
    while n := os.readv(disk, [part]):
        if part[:n] != source.read(n): sys.exit("the disk's file differs near byte %d" % source.tell())
    sys.exit("the disk's file is short" if source.read(1) else 0)
PY
}

# --- The load -----------------------------------------------------------------------------------------------------------
if [[ $mode == load ]]; then
    source=$(mktemp /dev/shm/mind-load.XXXXXX) target=$(mktemp /var/tmp/mind-load.XXXXXX) || exit 1
    load=
    trap 'kill "${load:-}" 2>/dev/null; rm -f "$source" "$target"' EXIT
    size=$(($(awk '/^MemTotal/ {print int($2 / 1048576)}' /proc/meminfo) >= 24 ? 4 : 2)) # GB: it lies in the memory too, beside stress-ng's half
    began=$(date '+%F %T'); say "The load: from $began, $minutes minutes, a file of $size GB a minute"
    before=$(counts); behind=$(late); hot="$(hottest cpu), $(hottest board)"; slowed=$(throttles)
    head -c "${size}G" /dev/urandom >"$source" || bad "no room in /dev/shm for $size GB"
    stress-ng --cpu 0 --vm 2 --vm-bytes 50% --verify --metrics-brief --timeout "${minutes}m" >stress.txt 2>&1 & load=$!
    rounds=0 cpu=0 board=0 slowest=0
    while kill -0 "$load" 2>/dev/null; do
        start=$SECONDS
        # Read back past the cache, so from the disk itself.
        if cat "$source" >"$target" && sync "$target" && on_the_disk "$target" "$source"; then rounds=$((rounds + 1)); else bad "the disk's file was not as written, $(date '+%T')"; fi
        took=$((SECONDS - start)); ((took > slowest)) && slowest=$took
        for place in cpu board; do now=$(hottest $place); ((${now%% *}+0 > ${!place%% *}+0)) && printf -v $place '%s' "$now"; done
        for ((i = took; i < 60; i += 5)); do kill -0 "$load" 2>/dev/null || break; sleep 5; done
    done
    wait "$load"; ended=$?; load=
    ((ended == 0)) || bad "stress-ng ended with $ended: $(grep -vE 'info:|metrc:' stress.txt | head -3 | tr '\n' ' ')"
    ((rounds)) || bad "the disk's file was never read back"
    rm -f stress.txt
    ((behind == $(late))) || bad "$disk did not answer in time $(($(late) - behind)) times during the load"
    [[ $before == "$(counts)" ]] || bad "SMART's counts changed: $(diff <(echo "$before") <(counts) | grep '^[<>]' | tr '\n' ' ')"
    if kernel_log; then
        value=$(journalctl -k -q --no-pager --since "$began" | faults | tail -8)
        [[ -z $value ]] && good "the kernel's log during the load: no fault" || bad "the kernel's log during the load: $value"
    fi
    ((${board%% *}+0 < 105)) || say "  note: a part of the board reached ${board%% *} C, likely its voltage regulators: air should reach their heat sinks beside the processor"
    say "  until $(date '+%F %T'): the file written and read back $rounds times, $slowest s at most; the hottest: the processor $cpu, the board $board (before: $hot); slowed down $(($(throttles) - slowed)) times"
fi

# --- The verdict --------------------------------------------------------------------------------------------------------
limits "After:"
((root || ${#unseen[@]} == 0)) || say "To see them: sudo bash $(realpath "$0" 2>/dev/null || echo gater_diag.sh)   (the log since the start covers a load that has ended)"
if ((${#wrong[@]})); then
    printf 'WRONG: %s\n' "${wrong[@]}" | tee -a "$REPORT"; say "GATER_DIAG_FAILED $(hostname)"; exit 1
fi
if ((${#unseen[@]})); then say "GATER_DIAG_OK_BUT_UNSEEN $(hostname)"; else say "GATER_DIAG_OK $(hostname)"; fi
