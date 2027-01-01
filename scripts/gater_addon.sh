#!/usr/bin/env bash
# The addon to check-gater.sh for MIND Core's builds and landing gate (000-KRN-0485). check-gater.sh is another project's
# script on the gate machines: it checks the user, the agent, KVM, Rust and eight packages. This one installs what our
# builds and suites need beside them, and checks that it works. One file, which needs no clone.
#
#   sudo bash gater_addon.sh [--dry-run]    the administrator: installs the missing packages, holds QEMU and the firmware
#   bash gater_addon.sh --check             gater: checks alone, changes nothing outside its home
#
# Idempotent: what is there is left as it is, nothing is removed, restarted or rebooted.
# For Ubuntu 24.04 and later. On 22.04, whose QEMU is too old, scripts/setup_build_env.sh does this and builds QEMU.
set -euo pipefail
export LC_ALL=C   # apt's and dpkg's words are parsed

PACKAGES=(
    build-essential pkg-config ca-certificates curl git python3 openssl iproute2 dpkg-dev rsync  # building, fetching, the netbench tap
    g++ g++-aarch64-linux-gnu                                                                    # the C++ ports, x86 and aarch64
    qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 ipxe-qemu                   # the QEMU suites
    dosfstools mtools e2fsprogs                                                                  # disk images
    swtpm swtpm-tools                                                                            # the TPM suites
    default-jre-headless                                                                         # the TLA+ models (TLC)
    sbsigntool python3-virt-firmware python3-pefile python3-cryptography                         # Secure Boot, signatures
    openssh-server openssh-client acl                                                            # the SSH clients' host tests
    ffmpeg                                                                                       # the cameras' and players' checks
    smartmontools stress-ng                                                                      # the hour of load before a machine is taken
)
# The gate's evidence is tied to their versions (MC-12.9), so an automatic update must not change them.
HELD=(qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 swtpm swtpm-tools)
GATER=gater
FREE_GB=60 # one lane's clone and temporary directory hold about 45

mode=${1:-install}
case $mode in install | --dry-run | --check) ;; *) sed -n '2,11p' "$0" >&2; exit 64 ;; esac
. /etc/os-release
version=${VERSION_ID%%.*}
[[ $ID == ubuntu && $version -ge 24 ]] || { echo "!!! $PRETTY_NAME: for Ubuntu 24.04 and later; on 22.04 run scripts/setup_build_env.sh" >&2; exit 65; }

there() { [[ $(dpkg-query -W -f='${db:Status-Status}' "$1" 2>/dev/null) == installed ]]; }

check() {
    local wrong=() name work
    bad() { wrong+=("$1"); }
    for name in "${PACKAGES[@]}"; do there "$name" || bad "package $name"; done
    for name in git python3 mcopy mtype mkfs.fat fsck.fat qemu-img swtpm java openssl sbsign ffmpeg ffprobe ssh-keygen \
                qemu-system-x86_64 qemu-system-aarch64 g++ aarch64-linux-gnu-g++; do
        command -v "$name" >/dev/null || bad "program $name"
    done
    for name in /usr/share/ovmf/OVMF.fd /usr/share/AAVMF/AAVMF_CODE.fd /usr/share/AAVMF/AAVMF_VARS.fd /usr/sbin/sshd; do [[ -f $name ]] || bad "file $name"; done
    python3 -c 'import tomllib, virt.firmware.varstore, virt.peutils, pefile, cryptography' 2>/dev/null || bad "Python's modules"
    for name in qemu-system-x86_64 qemu-system-aarch64; do
        [[ $("$name" -device help 2>/dev/null) == *'"usb-redir"'* ]] || bad "$name without usb-redir"
    done
    name=$(apt-mark showhold | sort | tr '\n' ' ')
    for work in "${HELD[@]}"; do [[ " $name " == *" $work "* ]] || bad "$work not held"; done
    # Under Ubuntu 26.04 AppArmor lets swtpm write in the home and not everywhere else, and /tmp is in memory: the gate
    # keeps its TMPDIR in ~/tmp there (000-KRN-0439). So swtpm is started once from there.
    mkdir -p "$HOME/tmp"; work=$(mktemp -d "$HOME/tmp/addon.XXXXXX")
    timeout 5 swtpm socket --tpm2 --tpmstate "dir=$work" --ctrl "type=unixio,path=$work/s" --flags not-need-init >/dev/null 2>&1 &
    for _ in 1 2 3 4 5 6 7 8; do [[ -S $work/s ]] && break; sleep .5; done
    [[ -S $work/s ]] || bad "swtpm does not start in $HOME/tmp"
    kill %1 2>/dev/null || true; wait 2>/dev/null || true
    rm -rf -- "$work"
    name=$(df --output=avail -BG "$HOME" | tail -1 | tr -dc 0-9)
    ((name >= FREE_GB)) || bad "$name GB free in $HOME, $FREE_GB wanted"
    echo "$PRETTY_NAME, $(qemu-system-x86_64 --version 2>/dev/null | head -1), $(nproc) CPUs, $(free -g | awk '/^Mem/ {print $2}') GB, $name GB free"
    if ((${#wrong[@]})); then printf 'MISSING: %s\n' "${wrong[@]}"; echo "GATER_ADDON_FAILED $(hostname)"; return 1; fi
    echo "GATER_ADDON_OK $(hostname)"
}

if [[ $mode == --check ]]; then check; exit; fi

[[ $(id -u) == 0 ]] || { echo "Run as root: sudo bash $0" >&2; exit 1; }
missing=()
for package in "${PACKAGES[@]}"; do there "$package" || missing+=("$package"); done
unheld=()
held=" $(apt-mark showhold | tr '\n' ' ') "
for package in "${HELD[@]}"; do [[ $held == *" $package "* ]] || unheld+=("$package"); done
echo ">>> Missing: ${missing[*]:-none}; not held yet: ${unheld[*]:-none}"
if ((${#missing[@]})); then
    export DEBIAN_FRONTEND=noninteractive NEEDRESTART_SUSPEND=1
    apt-get -o DPkg::Lock::Timeout=300 update -qq
    options=(-y --no-install-recommends --no-upgrade --no-remove -o DPkg::Lock::Timeout=300 -o Dpkg::Options::=--force-confold)
    if [[ $mode == --dry-run ]]; then options+=(--dry-run); fi
    apt-get install "${options[@]}" "${missing[@]}"
fi
if [[ $mode == --dry-run ]]; then echo ">>> Dry run: nothing changed"; exit 0; fi
if ((${#unheld[@]})); then apt-mark hold "${unheld[@]}"; fi
# The check runs as the user who builds, with a login's settings, from this same text.
runuser -l "$GATER" -c 'bash -s -- --check' <"$0"
