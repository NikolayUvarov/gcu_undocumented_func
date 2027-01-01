#!/bin/bash
# Builds MIND Core for aarch64 (QEMU `virt`, issues 201-203) into aarch64_root/: the UEFI bootloader (BOOTAA64.EFI),
# and every crate of 02_build.sh's USER_CRATES except the x86-only ones (the LEGACY ISA drivers),
# with the licences and the voice model as on the x86 image. The network driver is built without its legacy (port I/O)
# interface. With --fixtures, also the fault-test service in four variants (aarch64_root/fault-<case>.elf) for
# tests/aarch64_smoke.py, the busy fixture (aarch64_root/fixture-busy_app.elf) for the busy and smp suites and the
# updater's stand-in (aarch64_root/fixture-updater.elf) for the updater suite, and the others the suites name.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/aarch64_root"
TARGET=aarch64-unknown-none-softfloat
X86_ONLY=" ata ps2_kbd bcm_wifi rtl8168 rtw89_wifi linuxrt " # crate directories: port I/O (docs/legacy.md); bcm_wifi: no aarch64 target has the chip; linuxrt: x86-64 Linux programs (000-KRN-0430)
mapfile -t CRATES < <(sed -n '/^USER_CRATES=(/,/^)/{s/^ *"\([^"]*\)"$/\1/p}' "$ROOT/02_build.sh")
[[ ${#CRATES[@]} -gt 20 ]] || { echo "USER_CRATES not found in 02_build.sh" >&2; exit 1; }
rm -rf "$OUT"; mkdir -p "$OUT/EFI/BOOT" "$OUT/LICENSES" "$OUT/voice" "$OUT/diag"
# The bootloader and every crate build in parallel, a log each (000-KRN-0020).
source "$ROOT/scripts/build_jobs.sh"
yield_to_others
JOBS=$(build_jobs)
LOGS="$ROOT/code_handoff/build-aarch64"
ensure_toolchain "$ROOT" || exit 1
echo ">>> Building the bootloader, the kernel, the services and the programs for aarch64, $JOBS at a time (logs: $LOGS/)..."
declare -A SEEN=()
for entry in "${CRATES[@]}"; do
    crate=${entry%%:*}
    [[ "$X86_ONLY" == *" $crate "* ]] && continue
    # Without its aarch64 section a program links as a fixed-address executable the loaders refuse.
    grep -q "aarch64-unknown-none-softfloat" "$ROOT/$crate/.cargo/config.toml" || { echo "$crate/.cargo/config.toml has no [target.aarch64-unknown-none-softfloat] section" >&2; exit 1; }
done
if ! {
    printf 'bootloader\t%s\t%s\n' "$ROOT/bootloader" "cargo build --release --target aarch64-unknown-uefi"
    for entry in "${CRATES[@]}"; do
        crate=${entry%%:*}
        [[ "$X86_ONLY" == *" $crate "* || -n "${SEEN[$crate]:-}" ]] && continue
        SEEN[$crate]=1
        features=""; [[ "$crate" == virtio_net ]] && features=" --no-default-features"
        printf '%s\t%s\t%s\n' "${crate//\//-}" "$ROOT/$crate" "cargo build --release --target $TARGET$features"
    done
} | run_jobs "$LOGS" "$JOBS"; then
    echo "!!! aarch64 build failed: the failed builds are named above" >&2; exit 1
fi
cp "$ROOT/bootloader/target/aarch64-unknown-uefi/release/bootloader.efi" "$OUT/EFI/BOOT/BOOTAA64.EFI"
STAGED=() # every program; the kernel keeps its symbols, which tools/nitrogen_probe reads
for entry in "${CRATES[@]}"; do
    crate=${entry%%:*}; rest=${entry#*:}; bin=${rest%%:*}; out=${rest#*:}
    [[ "$X86_ONLY" == *" $crate "* ]] && continue
    cp "$ROOT/$crate/target/$TARGET/release/$bin" "$OUT/$out"
    [[ "$crate" == kernel ]] || STAGED+=("$OUT/$out")
done
strip_symbols "$ROOT" "${STAGED[@]}"
cp "$ROOT"/LICENSE-MIT "$ROOT"/LICENSE-APACHE "$ROOT"/THIRD_PARTY.md "$ROOT"/LICENSES/*.txt "$OUT/LICENSES/"
cp "$ROOT"/voice/model.bin "$ROOT"/voice/commands.txt "$OUT/voice/"
cp "$ROOT"/diag/*.msh "$OUT/diag/"
# Mozilla's public roots as tlsroots.pem, the committed copy checked against its record (000-NET-0046).
python3 "$ROOT/scripts/update_roots.py" --check
cp "$ROOT/third_party/roots/cacert.pem" "$OUT/tlsroots.pem"
if [[ "${1:-}" == --fixtures ]]; then
    for case in kernel_read text_write stack_exec undefined; do
        rustc --edition=2021 --target "$TARGET" --crate-type bin -C opt-level=2 -C panic=abort -C relocation-model=pic \
            -C link-arg=-T"$ROOT/app/linker.ld" -C link-arg=-pie -C link-arg=-zmax-page-size=4096 \
            -C link-arg=--no-dynamic-linker -C link-arg=-znotext -C link-arg=--fix-cortex-a53-843419 --cfg "case=\"$case\"" \
            --check-cfg 'cfg(case, values("kernel_read","text_write","stack_exec","undefined"))' \
            "$ROOT/tests/aarch64_fault.rs" -o "$OUT/fault-$case.elf"
    done
    # The busy fixture of the busy and smp suites (issue 203), a loop that never yields, and the random system calls of the syscalls suite (500-ASR-0002).
    for fixture in busy_app syscall_fuzz_app; do
        rustc --edition=2021 --target "$TARGET" --crate-type bin -C opt-level=2 -C panic=abort -C relocation-model=pic \
            -C link-arg=-T"$ROOT/app/linker.ld" -C link-arg=-pie -C link-arg=-zmax-page-size=4096 \
            -C link-arg=--no-dynamic-linker -C link-arg=-znotext -C link-arg=--fix-cortex-a53-843419 "$ROOT/tests/$fixture.rs" -o "$OUT/fixture-$fixture.elf"
    done
    # The updater's stand-in for the updater suite (351-KRN-0022).
    (cd "$ROOT/tests/updater_stub" && cargo build --release --target "$TARGET")
    cp "$ROOT/tests/updater_stub/target/$TARGET/release/updater_stub" "$OUT/fixture-updater.elf"
    # The Effector gateway's stand-in for the modes suite (750-KRN-0120, 0121).
    (cd "$ROOT/tests/gateway_stub" && cargo build --release --target "$TARGET")
    cp "$ROOT/tests/gateway_stub/target/$TARGET/release/gateway_stub" "$OUT/fixture-gateway.elf"
    # The stand-in radio for the station (550-NET-0018).
    (cd "$ROOT/tests/wlansim" && cargo build --release --target "$TARGET")
    cp "$ROOT/tests/wlansim/target/$TARGET/release/wlansim" "$OUT/fixture-wlansim.elf"
    # The shell suite's console programs: a secret line (000-APP-0126) and a write through a read-only store scope (311-APP-0121);
    # the wm suite's window whose program says its size late (000-APP-0302); the updater suite's files written without a
    # pause (100005-KRN-0459); the svckill suite's client of the network, sound and a camera (500-ASR-0020); the dma suite's
    # driver (205-KRN-0476); the usbaudio suite's program without the right to the microphone (205-DRV-0165).
    for stub in secret storewrite clip updread latewin writes streams dma levels; do
        (cd "$ROOT/tests/${stub}_stub" && cargo build --release --target "$TARGET")
        cp "$ROOT/tests/${stub}_stub/target/$TARGET/release/${stub}_stub" "$OUT/fixture-$stub.elf"
    done
    # The kernel that takes only the next handoff version, for a refused trial (351-KRN-0167).
    (cd "$ROOT/kernel" && cargo build --release --target "$TARGET" --features loader-abi-test --target-dir "$ROOT/kernel/target/loader-abi")
    cp "$ROOT/kernel/target/loader-abi/$TARGET/release/kernel" "$OUT/fixture-kernel-loader-abi.elf"
    # The kernel that reads a PL011 register and the hole after it through the contained read at boot (205-KRN-0376),
    # and lends SPIs above 15 as node lines, one raised through the GIC (205-KRN-0398).
    (cd "$ROOT/kernel" && cargo build --release --target "$TARGET" --features contained-read-test,node-line-test --target-dir "$ROOT/kernel/target/contained-read")
    cp "$ROOT/kernel/target/contained-read/$TARGET/release/kernel" "$OUT/fixture-kernel-contained-read.elf"
    # The init that keeps one empty VirtIO node's registers past READY and says what NODE_UPDATE answers (100004-KRN-0464).
    (cd "$ROOT/init" && cargo build --release --target "$TARGET" --features node-keep-test --target-dir "$ROOT/init/target/node-keep")
    cp "$ROOT/init/target/node-keep/$TARGET/release/init" "$OUT/fixture-init-node-keep.elf"
    # The VirtIO block driver that refuses every flush, for the store on such a drive (307-STO-0055).
    (cd "$ROOT/virtio_blk" && cargo build --release --target "$TARGET" --features refuse-flush-test --target-dir "$ROOT/virtio_blk/target/refuse-flush")
    cp "$ROOT/virtio_blk/target/refuse-flush/$TARGET/release/virtio_blk" "$OUT/fixture-virtio-refuse.elf"
fi
# No program, nor the loader, holds the instructions of the Cortex-A53 erratum 843419: .cargo/config.toml's option parts them,
# and the loader's linker (PE) has no such option (000-KRN-0454).
python3 "$ROOT/scripts/check_a53.py" "$OUT"
# The bootloader signed for Secure Boot if $MIND_SECURE_BOOT_KEYS names the keys (351-UPD-0012), then the boot
# manifest and its signature over everything staged (350-UPD-0002).
if [[ -n "${MIND_SECURE_BOOT_KEYS:-}" ]]; then
    python3 "$ROOT/scripts/secure_boot.py" sign "$OUT/EFI/BOOT/BOOTAA64.EFI" "$MIND_SECURE_BOOT_KEYS" "$OUT/EFI/BOOT/BOOTAA64.EFI"
fi
# With $MIND_UPDATE_EVERY (whole seconds), the release carries the updater's period in its slot (351-UPD-0036).
rm -f "$OUT/period.txt"
if [[ -n "${MIND_UPDATE_EVERY:-}" ]]; then
    [[ "$MIND_UPDATE_EVERY" =~ ^[0-9]+$ ]] || { echo "MIND_UPDATE_EVERY must be whole seconds, not '$MIND_UPDATE_EVERY'" >&2; exit 1; }
    printf '# the updater checks this often, in place of update.txt'"'"'s period (351-UPD-0036)\nevery %s\n' "$MIND_UPDATE_EVERY" > "$OUT/period.txt"
fi
python3 "$ROOT/scripts/sign_manifest.py" "$OUT"
echo ">>> aarch64 build ready: $OUT"
