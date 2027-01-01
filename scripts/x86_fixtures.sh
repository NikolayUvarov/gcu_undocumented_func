#!/usr/bin/env bash
# The x86 test programs and kernel variants of the QEMU suites, for CI and scripts/ci_local.sh: each build fails the run
# (175-KRN-0046). Cargo rebuilds a variant whose sources changed; a failed build stops the run before stale outputs are tested.
# MIND_TEST_OUT: where the test programs and kernel variants go (default $TMPDIR, else /tmp; ci_local.sh passes it).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
OUT=${MIND_TEST_OUT:-${TMPDIR:-/tmp}}
for fixture in busy_app isolation_app heap_app block_app syscall_fuzz_app; do
    rustc --edition=2021 --target x86_64-unknown-none --crate-type bin -C opt-level=3 -C panic=abort \
        -C relocation-model=pic -Z relax-elf-relocations=yes -C link-arg=-Tapp/linker.ld \
        "tests/$fixture.rs" -o "$OUT/mind-core-$fixture.elf"
done
(cd tests/updater_stub && cargo build --release --target-dir "$OUT/mind-updater-target")
(cd tests/gateway_stub && cargo build --release --target-dir "$OUT/mind-gateway-target") # the Effector gateway's stand-in (750-KRN-0121)
(cd tests/secret_stub && cargo build --release --target-dir "$OUT/mind-secret-target") # a console program asking for a secret line (000-APP-0126)
(cd tests/storewrite_stub && cargo build --release --target-dir "$OUT/mind-storewrite-target") # a write through a read-only store scope (311-APP-0121)
(cd tests/clip_stub && cargo build --release --target-dir "$OUT/mind-clip-target") # the clipboard from a program in front and behind (000-APP-0032)
(cd tests/updread_stub && cargo build --release --target-dir "$OUT/mind-updread-target") # the updater's reading client lent to a program (100003-APP-0151)
(cd tests/latewin_stub && cargo build --release --target-dir "$OUT/mind-latewin-target") # a window whose program says its size late (000-APP-0302)
(cd tests/charge_stub && cargo build --release --target-dir "$OUT/mind-charge-target") # the battery service's stand-in (100005-APP-0369)
(cd tests/writes_stub && cargo build --release --target-dir "$OUT/mind-writes-target") # files written without a pause while the machine restarts (100005-KRN-0459)
(cd tests/streams_stub && cargo build --release --target-dir "$OUT/mind-streams-target") # a client that never stops asking a service being stopped (500-ASR-0020)
(cd tests/dma_stub && cargo build --release --target-dir "$OUT/mind-dma-target") # a DMA region mapped cached, in usb_host's place (205-KRN-0476)
(cd tests/levels_stub && cargo build --release --target-dir "$OUT/mind-levels-target") # the audio levels through a plain client (000-DRV-0057)
(cd tests/video_stub && cargo build --release --target-dir "$OUT/mind-video-target") # two cameras at once through the video gateway (158-DRV-0082)
(cd tests/audio_stub && cargo build --release --target-dir "$OUT/mind-audio-target") # capture and playback together through audio_gw (000-DRV-0093)
(cd usb_host && cargo build --release --features defer-every-bulk --target-dir "$OUT/mind-usbhost-defer-target") # every bulk transfer answered from the loop (000-DRV-0101)
(cd usb_host && cargo build --release --features lose-a-poll --target-dir "$OUT/mind-usbhost-poll-target") # a polled endpoint that fails once (000-DRV-0177)
(cd nvme && cargo build --release --features write-probe --target-dir "$OUT/mind-nvme-probe-target") # a read-only instance tries every way to change its disk (213-DRV-0060)
(cd nvme && cargo build --release --features write-probe,read-only-word --target-dir "$OUT/mind-nvme-word-target") # the first instance read-only by init's word, tried the same way (205-DRV-0137)
(cd tests/wlansim && cargo build --release --target-dir "$OUT/mind-wlansim-target") # the stand-in radio (550-NET-0018)
(cd virtio_net && cargo build --release --features late-attach --target-dir "$OUT/mind-late-attach-target") # 000-NET-0036
(cd tests/wlansim && cargo build --release --features slow --target-dir "$OUT/mind-wlansim-slow-target") # 550-NET-0030
(cd tests/wlansim && cargo build --release --features no-country --target-dir "$OUT/mind-wlansim-nocountry-target") # 550-NET-0035
(cd keystore && cargo build --release --features late-tpm-test --target-dir "$OUT/mind-keystore-late-target") # a TPM that answers late (801-NET-0087)
(cd virtio_blk && cargo build --release --features refuse-flush-test --target-dir "$OUT/mind-virtio-refuse-target") # a drive that refuses every flush (307-STO-0055)
(cd tests/wlansim && cargo build --release --features self-tuned --target-dir "$OUT/mind-wlansim-selftuned-target") # 801-NET-0085
(cd tests/wlansim && cargo build --release --features busy --target-dir "$OUT/mind-wlansim-busy-target") # 801-NET-0095
for variant in panic:panic abi:abi loader-abi:loader-abi trial:trial x2apic:x2apic bar-move:bar xsave-pad:xsave-pad protection:protection tsc-skew:tsc-skew watchdog:watchdog watchdog-late:watchdog-late; do
    (cd kernel && cargo build --release --features "${variant%%:*}-test" --target-dir "$OUT/mind-${variant#*:}-target")
done
