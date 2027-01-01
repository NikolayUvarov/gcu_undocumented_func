#!/bin/bash
# Runs the CI's groups (.github/workflows/ci.yml) on this machine and prints a PASS/FAIL table.
# Usage: scripts/ci_local.sh [WHAT] [--only host,x86,aarch64] [--tap] [--ladybird] [--no-merge] [--keep] [--list]
#   WHAT (default: the working tree as it is):
#     --main         origin/main;
#     --ref BRANCH   origin/BRANCH merged with origin/main (repeatable);
#     --all          origin/main, then every other origin branch merged with origin/main.
#   Branches are fetched and tested in temporary worktrees ($CI_LOCAL_WORK, default $TMPDIR/mind-ci-work); this tree is not touched.
#   --only  the parts to run (default: all three); --tap  also the netbench group over a tap interface (sudo);
#   --ladybird  also the Ladybird browser groups on x86 and aarch64 (ports/ladybird/, needs GCC 13+ or Clang 19+);
#   --no-merge  test branches as they are; --keep  keep the worktrees; --list  print the groups and exit.
#   --group TEXT  only the groups whose name contains TEXT (repeatable); --group =NAME the group named so alone; a part's
#     build runs only when named, so the groups after it use the tree's earlier build: a long part in steps of its own
#     (docs/effector.md).
# Logs: $CI_LOCAL_LOGS (default $TMPDIR/mind-ci-local), one file per group, one directory per branch.
# SSH host tests: $MIND_SSHD selects an absolute server path (default /usr/sbin/sshd).
# Temporary files: under $TMPDIR (default /tmp). Two runs with different TMPDIR share no file and no lock, so two tracks'
#   runs can share a machine (000-KRN-0092, docs/effector.md).
# Needs (Ubuntu 24.04): qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 ipxe-qemu dosfstools mtools swtpm,
# rustup; the toolchain comes from rust-toolchain.toml. Keep the groups in step with ci.yml.
set -uo pipefail
SELF="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
ROOT="$(cd "$(dirname "$SELF")/.." && pwd)"
source "$HOME/.cargo/env" 2>/dev/null || true
TMP="${TMPDIR:-/tmp}"
mkdir -p "$TMP" || exit 2
export MIND_TEST_OUT="${MIND_TEST_OUT:-$TMP}" # where scripts/x86_fixtures.sh and host_tests.sh put what they build
LOGS="${CI_LOCAL_LOGS:-$TMP/mind-ci-local}"
WORK="${CI_LOCAL_WORK:-$TMP/mind-ci-work}"
ONLY="host,x86,aarch64"
TAP=0
LADYBIRD=0
LIST=0
MERGE=1
KEEP=0
TREE=""
REFS=()
ALL=0
PICK=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --only) ONLY="$2"; shift 2 ;;
        --group) PICK+=("$2"); shift 2 ;;
        --tap) TAP=1; shift ;;
        --ladybird) LADYBIRD=1; shift ;;
        --list) LIST=1; shift ;;
        --main) REFS+=(main); shift ;;
        --ref) REFS+=("${2#origin/}"); shift 2 ;;
        --all) ALL=1; shift ;;
        --no-merge) MERGE=0; shift ;;
        --keep) KEEP=1; shift ;;
        --tree) TREE="$2"; shift 2 ;; # internal: run the groups in this tree
        -h|--help) sed -n '2,14p' "$SELF"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
want() { [[ ",$ONLY," == *",$1,"* ]]; }

OVMF=/usr/share/ovmf/OVMF.fd
X86="python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware $OVMF \
 --busy-elf $MIND_TEST_OUT/mind-core-busy_app.elf --isolation-elf $MIND_TEST_OUT/mind-core-isolation_app.elf --syscalls-elf $MIND_TEST_OUT/mind-core-syscall_fuzz_app.elf \
 --heap-elf $MIND_TEST_OUT/mind-core-heap_app.elf --block-elf $MIND_TEST_OUT/mind-core-block_app.elf --updater-elf $MIND_TEST_OUT/mind-updater-target/x86_64-unknown-none/release/updater_stub \
 --panic-kernel $MIND_TEST_OUT/mind-panic-target/x86_64-unknown-none/release/kernel --abi-kernel $MIND_TEST_OUT/mind-abi-target/x86_64-unknown-none/release/kernel \
 --loader-abi-kernel $MIND_TEST_OUT/mind-loader-abi-target/x86_64-unknown-none/release/kernel --trial-kernel $MIND_TEST_OUT/mind-trial-target/x86_64-unknown-none/release/kernel --bar-kernel $MIND_TEST_OUT/mind-bar-target/x86_64-unknown-none/release/kernel"
A64="python3 tests/qemu_smoke.py --arch aarch64"

# Python 3.11 for the host tests where python3 is older (Ubuntu 22.04): the venv of scripts/setup_build_env.sh, first in
# PATH for that group alone (000-KRN-0200); the builds and the Secure Boot groups use the system's pefile and virt-firmware.
HOST_TESTS_PATH=$PATH
python3 -c 'import tomllib' 2>/dev/null || [[ ! -x /opt/mind-python3.11/bin/python3 ]] || HOST_TESTS_PATH=/opt/mind-python3.11/bin:$PATH

# Group name | command; a failed "build" step skips the rest of its part. No group runs much past 15 minutes on un-rizen,
# so the gate's lanes share them out evenly (suites timed one by one on 2026-10-29).
HOST_GROUPS=(
    "build (x86)|build_clean ./02_build.sh"
    "network driver without legacy|(cd virtio_net && cargo build --release --no-default-features --target-dir $TMP/virtio-net-modern-only)"
    "host tests|scripts/host_tests.sh --part files"
    "host tests, crates|scripts/host_tests.sh --part crates"
    "models (TLC)|scripts/model_check.sh"
    "NRL checks|bash nrl/tools/check.sh"
    "POSIX and cross-toolchain on x86|python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware $OVMF --suites posix"
)
X86_GROUPS=(
    "build (x86 test programs)|scripts/x86_fixtures.sh"
    "x86: boot, display, shell, memory, clock|$X86 --suites boot,display,normal,memory,dma,dzen,power,i2chid"
    "x86: network|$X86 --suites net,hub,hubupdate"
    "x86: TLS and Effector|$X86 --suites tls,effector"
    # The communication clients, `ask` and `agent` against their stubs on the host (000-KRN-0364, for COM and AGT).
    "x86: the communication clients and the agents|$X86 --suites msg,mail,tgtxt,www,mast,ask,agent"
    # A clone, an edit built on the host, MindVM's and Marain's programs (000-ASR-0018): in no group before.
    "x86: git, builds and portable programs|$X86 --suites mgit,mbuild,mindvm,mrnpilot"
    "x86: a developer's release through the Effector agent|$X86 --suites effector-update,effector-packages,package"
    "x86: a release that loses the server, rolled back|$X86 --suites rollback"
    "x86: services, storage, audio|$X86 --suites services,ahci,audio,tts,listen,hda,usbaudio,usbload,usbpolls,link,modes"
    "x86: scheduling, isolation, heap|$X86 --suites busy,smp,isolation,heap,syscalls,ladybird_kernel,svckill"
    "x86: keys, shell, tools|$X86 --suites keys,shell,tools,bench,windows,tablet,usb,ehci,ohci,nnd,iso,cameras"
    "x86: the window manager|$X86 --suites wm"
    "x86: files and block writes|$X86 --suites vfs,disk,block,store,storefaults,drvkill"
    "x86: the editor, tables and readers|$X86 --suites edit,read"
    "x86: the documents of write|$X86 --suites write"
    "x86: the updater and an update through the link|$X86 --suites updater,linkupdate"
    "x86: power lost during an update|$X86 --suites powerloss"
    "x86: the cable with no words|$X86 --suites cable"
    "x86: an update from the previous release|OVMF=$OVMF scripts/previous_release.sh x86_64"
    "x86: NVMe boot disk|$X86 --disk nvme --suites vfs,nvme2,nvmeagain"
    "x86: 16 CPUs|$X86 --cpus 16 --suites normal"
    "x86: RAM above 4 GiB|$X86 --memory 6G --suites normal,display,net,vfs,fill"
    "x86: one CPU|$X86 --cpus 1 --suites smp,isolation,heap,syscalls,services,ladybird_kernel"
    "x86: AVX state|$X86 --cpu-model max --suites busy,smp"
    "x86: AVX state, one CPU|$X86 --cpu-model max --cpus 1 --suites busy,smp"
    "x86: no PIT|$X86 --machine pit=off --suites normal,busy"
    # Rattle's Linux programs under linuxrt (000-LNK-0064): AVX2 on 4 CPUs and on one, then qemu64 without it; skipped without Rattle.
    "x86: Linux programs under linuxrt|scripts/rattle_programs.sh && $X86 --cpu-model max --suites linux && $X86 --cpu-model max --cpus 1 --suites linux && $X86 --suites linux"
    "x86: x2APIC|$X86 --cpu-model max --kernel $MIND_TEST_OUT/mind-x2apic-target/x86_64-unknown-none/release/kernel --suites normal,busy,smp,isolation"
    "x86: padded vector area|$X86 --cpu-model max --kernel $MIND_TEST_OUT/mind-xsave-pad-target/x86_64-unknown-none/release/kernel --suites busy,smp,isolation"
    "x86: protection probes|$X86 --cpu-model max --kernel $MIND_TEST_OUT/mind-protection-target/x86_64-unknown-none/release/kernel --suites isolation"
    "x86: TSC measured again|$X86 --kernel $MIND_TEST_OUT/mind-tsc-skew-target/x86_64-unknown-none/release/kernel --suites clock"
    "x86: the watchdog|$X86 --kernel $MIND_TEST_OUT/mind-watchdog-target/x86_64-unknown-none/release/kernel --watchdog-late-kernel $MIND_TEST_OUT/mind-watchdog-late-target/x86_64-unknown-none/release/kernel --suites watchdog"
    "x86: USB image|python3 scripts/make_usb_image.py --no-build --force && python3 tests/usb_image_smoke.py --firmware $OVMF"
    "x86: Secure Boot with our keys|python3 tests/secure_boot_smoke.py && python3 tests/dbx_update_smoke.py"
    "x86: reproducible build|scripts/reproducible.sh"
    # The benchmark on user networking, checked as GitHub ran it (000-KRN-0338); over a tap interface with --tap.
    "x86: network benchmark|$X86 --suites netbench"
)
[[ $TAP == 1 ]] && X86_GROUPS+=("x86: network benchmark (tap)|tap_bench")
[[ $LADYBIRD == 1 ]] && X86_GROUPS+=("x86: the Ladybird browser|$X86 --suites ladybird && python3 tests/ladybird_wm_net_qemu.py --qemu qemu-system-x86_64 --firmware $OVMF")
A64_GROUPS=(
    "build (aarch64)|ARCH=aarch64 build_clean ./02_build.sh --fixtures"
    "aarch64: boot and fault containment|python3 tests/aarch64_smoke.py"
    # The image written to a stick, booted from xHCI, its log partition read on the host (000-KRN-0336): GitHub alone ran it.
    "aarch64: USB image|python3 scripts/make_usb_image.py --arch aarch64 --no-build --force && python3 tests/usb_image_smoke.py --arch aarch64"
    "aarch64: programs, shell and four CPUs|$A64 --suites normal,shell,bench,smp,busy,syscalls,dma,usb,usbaudio,ehci,ohci,devicetree,efivar,nnd,ladybird_kernel"
    # The tools as aarch64's virt shows them: a 37-row screen, a VirtIO tablet, BOOTAA64.EFI (000-APP-0137, 000-KRN-0240).
    "aarch64: tools|$A64 --suites tools,iso,ladybird_kernel"
    "aarch64: files and the block store|$A64 --suites vfs,store,storefaults,drvkill"
    "aarch64: network|$A64 --suites net,svckill"
    "aarch64: TLS and Effector|$A64 --suites tls,effector"
    "aarch64: the communication clients and the agents|$A64 --suites msg,mail,tgtxt,www,mast,ask,agent"
    "aarch64: git, builds and portable programs|$A64 --suites mgit,mbuild,mindvm,mrnpilot"
    "aarch64: a developer's release through the Effector agent|$A64 --suites effector-update,effector-packages,package"
    "aarch64: a release that loses the server, rolled back|$A64 --suites rollback"
    "aarch64: the updater and the modes|$A64 --suites updater,modes,bootkeys"
    "aarch64: an update through the link|$A64 --suites linkupdate"
    "aarch64: power lost during an update|$A64 --suites powerloss"
    "aarch64: the cable with no words|$A64 --suites cable"
    "aarch64: an update from the previous release|scripts/previous_release.sh aarch64"
    "aarch64: the link|$A64 --suites link"
    # At EL2 as well (100004-PRT-0014): AAVMF starts the loader there when the guest has it, with the GICv3 system registers.
    "aarch64: RAM, ACPI and PCI above 4 GiB|$A64 --suites normal,fill --machine virt,gic-version=3,highmem=on,virtualization=on --memory 6G"
    "aarch64: network above 4 GiB|$A64 --suites net --machine virt,gic-version=3,highmem=on --memory 6G"
    "aarch64: GICv2 with GICv2m|$A64 --suites normal,smp,net --machine virt,gic-version=2,highmem=off"
    # U-Boot's UEFI and no ACPI, as Tow-Boot gives the PinePhone: the board from the device tree (100000-PRT-0009), on the
    # phone's core: no PAN, and no RNDR, so no device key for net's SFTP login (net runs on the other groups). At EL2, where
    # U-Boot starts EFI applications on the Allwinner boards and the phone (100004-PRT-0014).
    "aarch64: the board from a device tree, under U-Boot|$A64 --suites normal,smp --uboot \$(scripts/fetch_uboot.sh) --machine virt,acpi=off,gic-version=2,highmem=off,virtualization=on --cpu-model cortex-a53"
    "aarch64: NVMe boot disk|$A64 --suites vfs,nvmeagain --disk nvme"
    "aarch64: 16 CPUs|$A64 --cpus 16 --suites normal"
)
[[ $LADYBIRD == 1 ]] && A64_GROUPS+=("aarch64: the Ladybird browser|$A64 --suites ladybird && python3 tests/ladybird_wm_net_qemu.py --arch aarch64")

tap_bench() {
    ip link show mindtap0 >/dev/null 2>&1 || {
        sudo ip tuntap add dev mindtap0 mode tap user "$(id -un)" && sudo ip addr add 10.0.2.2/24 dev mindtap0 &&
            sudo ip link set mindtap0 up
    } || return 1
    python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware "$OVMF" --suites netbench --tap mindtap0 --bench-runs 2
}

# A build, then the tree as GitHub's CI checked it (000-KRN-0338): the build changed no tracked file (a clone may hold
# changes from before; only the build's count), and the IDL bindings are what the .wit files give.
build_clean() {
    local before; before=$(git diff HEAD | sha256sum)
    "$@" || return 1
    python3 scripts/mind_idl.py --check || return 1
    [[ "$(git diff HEAD | sha256sum)" == "$before" ]] || { echo "THE BUILD CHANGED TRACKED FILES:"; git status --short --untracked-files=no; return 1; }
}

# With --group, a group runs only if its name contains one of the texts, or is the one named after "=".
selected() { local g; [[ ${#PICK[@]} == 0 ]] && return 0; for g in "${PICK[@]}"; do if [[ $g == =* ]]; then [[ $1 == "${g#=}" ]] && return 0; elif [[ $1 == *"$g"* ]]; then return 0; fi; done; return 1; }
if [[ $LIST == 1 ]]; then
    for entry in $(want host && printf '%s\n' "${HOST_GROUPS[@]%%|*}" | tr ' ' '\001'; want x86 && printf '%s\n' "${X86_GROUPS[@]%%|*}" | tr ' ' '\001';
                   want aarch64 && printf '%s\n' "${A64_GROUPS[@]%%|*}" | tr ' ' '\001'); do
        entry=$(tr '\001' ' ' <<<"$entry"); selected "$entry" && echo "$entry"
    done
    exit 0
fi

cd "${TREE:-$ROOT}" || exit 2
# Missing tools are reported up front, not as a failure in the middle of the run.
missing=()
for tool in cargo rustup python3 mcopy mkfs.fat qemu-img swtpm; do command -v "$tool" >/dev/null || missing+=("$tool"); done
want host && selected "models (TLC)" && { command -v java >/dev/null || missing+=(java); } # "build (x86)" is of the host part too, and a machine that only builds has no Java (000-KRN-0435)
SSHD_PATH=${MIND_SSHD:-/usr/sbin/sshd}
want host && { selected "host tests" || selected "host tests, crates"; } && { [[ $SSHD_PATH == /* && -f $SSHD_PATH && -x $SSHD_PATH ]] || missing+=("sshd (openssh-server or MIND_SSHD: $SSHD_PATH)"); } # the SSH client's host tests (351-NET-0026)
{ want x86 || want host; } && { command -v qemu-system-x86_64 >/dev/null || missing+=(qemu-system-x86_64); [[ -f $OVMF ]] || missing+=("$OVMF"); }
want aarch64 && { command -v qemu-system-aarch64 >/dev/null || missing+=(qemu-system-aarch64); { MIND_AAVMF=$(scripts/fetch_aavmf.sh) && export MIND_AAVMF; } || missing+=(AAVMF); } # Ubuntu 26.04's own does not start (000-KRN-0485)
want host && selected "host tests" && { PATH=$HOST_TESTS_PATH python3 -c 'import tomllib' 2>/dev/null || missing+=("Python 3.11 or later (tomllib): sudo scripts/setup_build_env.sh --only python $(id -un)"); } # scripts/models.py and tests/models_host.rs; "build (x86)" of the host part does not need it
if [[ $LADYBIRD == 1 ]]; then
    want x86 && { command -v clang++ >/dev/null || command -v g++ >/dev/null || missing+=("g++ >= 13 or clang++ >= 19"); }
    want aarch64 && { command -v clang++ >/dev/null || command -v aarch64-linux-gnu-g++ >/dev/null || missing+=("aarch64-linux-gnu-g++ >= 13 or clang++ >= 19"); }
fi
if [[ ${#missing[@]} -gt 0 ]]; then
    echo "Missing: ${missing[*]}" >&2
    echo "sudo apt-get install -y --no-install-recommends qemu-system-x86 qemu-system-arm qemu-utils ovmf qemu-efi-aarch64 ipxe-qemu dosfstools mtools swtpm swtpm-tools default-jre-headless" >&2
    exit 2
fi
# No self-update check: it needs the network, and a failed check would stop the run before any group (000-KRN-0135).
rustup toolchain install --no-self-update >/dev/null || exit 2

# Branches: each in its own worktree, merged with main unless --no-merge, then this script with --tree.
safe() { tr -c 'A-Za-z0-9._\n-' '_' <<<"$1"; }
if [[ ${#REFS[@]} -gt 0 || $ALL == 1 ]]; then
    exec 9>"$TMP/mind-ci-local.lock"
    flock -n 9 || { echo "Another ci_local.sh run is in progress." >&2; exit 3; }
    git fetch origin --prune --quiet || { echo "git fetch failed" >&2; exit 2; }
    if [[ $ALL == 1 ]]; then
        REFS=(main)
        while read -r ref; do [[ $ref != main && $ref != HEAD ]] && REFS+=("$ref"); done \
            < <(git for-each-ref --sort=-committerdate --format='%(refname:lstrip=3)' refs/remotes/origin)
    fi
    rm -rf "$LOGS"; mkdir -p "$LOGS" "$WORK"
    SUMMARY=(); FAILED=0
    opts=(--only "$ONLY"); [[ $TAP == 1 ]] && opts+=(--tap); [[ $LADYBIRD == 1 ]] && opts+=(--ladybird)
    for g in "${PICK[@]}"; do opts+=(--group "$g"); done
    for ref in "${REFS[@]}"; do
        name=$(safe "$ref"); wt="$WORK/$name"
        if ! git rev-parse -q --verify "origin/$ref^{commit}" >/dev/null; then
            SUMMARY+=("FAIL  $ref (no origin/$ref)"); FAILED=1; continue
        fi
        git worktree remove --force "$wt" 2>/dev/null; rm -rf "$wt"; git worktree prune
        git worktree add --detach --quiet "$wt" "origin/$ref" || { SUMMARY+=("FAIL  $ref (worktree)"); FAILED=1; continue; }
        what="$ref @ $(git -C "$wt" rev-parse --short HEAD)"
        if [[ $ref != main && $MERGE == 1 ]]; then
            what+=" + main @ $(git rev-parse --short origin/main)"
            if ! git -C "$wt" -c user.name=ci-local -c user.email=ci-local@localhost merge --no-edit origin/main \
                >"$LOGS/$name-merge.log" 2>&1; then
                SUMMARY+=("FAIL  $what: merge conflict with main ($LOGS/$name-merge.log)"); FAILED=1
                [[ $KEEP == 1 ]] || git worktree remove --force "$wt"
                continue
            fi
        fi
        echo; echo "=== $what"
        # A branch is tested with its own groups when it has this script.
        runner="$SELF"; [[ -x "$wt/scripts/ci_local.sh" ]] && runner="$wt/scripts/ci_local.sh"
        CI_LOCAL_LOGS="$LOGS/$name" "$runner" --tree "$wt" "${opts[@]}"; status=$?
        if [[ $status == 0 ]]; then SUMMARY+=("PASS  $what"); else SUMMARY+=("FAIL  $what (logs: $LOGS/$name)"); FAILED=1; fi
        [[ $KEEP == 1 ]] || git worktree remove --force "$wt"
    done
    echo; echo "=== Summary"; printf '%s\n' "${SUMMARY[@]}" | tee "$LOGS/summary.txt"
    exit $FAILED
fi

rm -rf "$LOGS"; mkdir -p "$LOGS"
NAMES=(); RESULTS=(); TIMES=()
FAILED=0
run_part() {
    local entry name cmd log start status skip=0 n=${#NAMES[@]}
    for entry in "$@"; do
        name=${entry%%|*}; cmd=${entry#*|}
        selected "$name" || continue
        n=$((n + 1)); log="$LOGS/$(printf '%02d' $n)-$(tr -c 'A-Za-z0-9\n' '_' <<<"$name").log"
        NAMES+=("$name")
        if [[ $skip == 1 ]]; then RESULTS+=(SKIP); TIMES+=(-); echo "SKIP  $name"; continue; fi
        echo "....  $name"
        rm -f "$TMP"/mind-core-*.log
        start=$(date +%s)
        if [[ $name == "host tests"* ]]; then (PATH=$HOST_TESTS_PATH; eval "$cmd") >"$log" 2>&1; else eval "$cmd" >"$log" 2>&1; fi; status=$?
        TIMES+=("$(( $(date +%s) - start ))s")
        if [[ $status == 0 ]]; then
            RESULTS+=(PASS); echo "PASS  $name"
        else
            RESULTS+=(FAIL); FAILED=1; echo "FAIL  $name  (log: $log)"
            cp "$TMP"/mind-core-*.log "$LOGS/" 2>/dev/null
            [[ $name == build* ]] && skip=1
        fi
    done
}
# x86 parts first: the aarch64 build replaces the shared outputs.
want host && run_part "${HOST_GROUPS[@]}"
if want x86; then
    want host || X86_GROUPS=("${HOST_GROUPS[0]}" "${X86_GROUPS[@]}")
    run_part "${X86_GROUPS[@]}"
fi
want aarch64 && run_part "${A64_GROUPS[@]}"

echo
printf '%-6s %-8s %s\n' RESULT TIME GROUP
for i in "${!NAMES[@]}"; do printf '%-6s %-8s %s\n' "${RESULTS[$i]}" "${TIMES[$i]}" "${NAMES[$i]}"; done
echo "Logs: $LOGS"
[[ -n "$(git status --porcelain)" ]] && echo "Note: the working tree is not clean (CI's build fails on that):" && git status --short
exit $FAILED
