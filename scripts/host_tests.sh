#!/usr/bin/env bash
# The host tests of CI's build job and of scripts/ci_local.sh: each compile and each test fails the run (175-KRN-0046).
# MIND_TEST_OUT: where the test binaries go (default $TMPDIR, else /tmp).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
OUT=${MIND_TEST_OUT:-${TMPDIR:-/tmp}}
# --part files: tests/'s files and the scripts' tests; --part crates: what Cargo builds, with the GPU kernels, the RP2
# link's firmware and SSH against OpenSSH; no part: both, as CI runs them. The gate runs the two as groups of their own,
# each well inside its 3300 s (000-KRN-0405).
PART=all
[[ ${1:-} == --part ]] && PART=${2:-}
case $PART in all|files|crates) ;; *) echo "usage: scripts/host_tests.sh [--part files|crates]" >&2; exit 2 ;; esac
# A line for each command that took 5 s or more, for the groups to be cut by measured times (000-KRN-0487).
began=$SECONDS was=
trap 'if (( SECONDS - began >= 5 )); then echo "NOTE: $((SECONDS - began)) s: $was ${test:-}"; fi; began=$SECONDS was=$BASH_COMMAND' DEBUG
files() { [[ $PART != crates ]]; }
crates() { [[ $PART != files ]]; }
if files; then
rustc --edition=2021 --test tests/runtime.rs -o "$OUT/runtime-tests"
"$OUT/runtime-tests"
rustc --edition=2021 --test tests/tts_host.rs -o "$OUT/tts-tests"
"$OUT/tts-tests"
# Every tests/*_host.rs, but those built on a line of their own (flags, a crate, an order): a new test needs no line
# here, so tracks that add tests do not meet in this file (000-KRN-0238). They compile side by side, MIND_HOST_JOBS at
# once (8 by default), the first failure stopping the rest (000-KRN-0405).
OWN_LINES=" aquarium blockstore bt_h4 gfx9_kernels hostname index journal listen network_budget nts regdb rtw89_service rtw89_station_filter tls_exporter tts vector voice "
tests=()
for file in tests/*_host.rs; do
    test=$(basename "$file" _host.rs)
    [[ $OWN_LINES == *" $test "* ]] || tests+=("$test")
done
printf '%s\n' "${tests[@]}" | xargs -P "${MIND_HOST_JOBS:-8}" -I{} sh -c \
    'rustc --edition=2021 --test "tests/$1_host.rs" -o "$0/$1-tests" > "$0/$1-build.log" 2>&1 || { cat "$0/$1-build.log"; exit 255; }' "$OUT" {}
# They run MIND_HOST_RUNS at once too (4 by default), each with its output kept, which is printed in name order at the end
# (000-KRN-0487): one after another they took 12 of the group's 18 minutes. A test names what it writes by its process or its
# own name; one that measures time has a line of its own below. The first failure is printed alone, and ends the run.
printf '%s\n' "${tests[@]}" | xargs -P "${MIND_HOST_RUNS:-4}" -I{} bash -c \
    'start=$SECONDS; if "$0/$1-tests" > "$0/$1-run.log" 2>&1; then echo "NOTE: $1: $((SECONDS - start)) s" >> "$0/$1-run.log"; else cat "$0/$1-run.log"; echo "FAIL: tests/$1_host.rs"; exit 255; fi' "$OUT" {}
for test in "${tests[@]}"; do cat "$OUT/$test-build.log" "$OUT/$test-run.log"; done # its warnings, beside its run
fi
if crates; then
# The WPA2-PSK library uses RustCrypto crates, so Cargo builds its tests and the station's (550-NET-0016, 0017).
cargo test --quiet --manifest-path wpa/Cargo.toml --target-dir "$OUT/wpa-target"
cargo test --quiet --manifest-path dot11/Cargo.toml --target-dir "$OUT/wpa-target" # the station (550-NET-0017)
cargo test --quiet --lib --manifest-path aic8800/Cargo.toml --target-dir "$OUT/wpa-target" # the AIC8800 as a wlanfm 1.1 radio, the WPA2 exchange on the host (205-DRV-0141)
cargo test --quiet --manifest-path apppkg/Cargo.toml --target-dir "$OUT/wpa-target" # signed application packages (750-UPD-0019)
cargo test --quiet --manifest-path improve/proto/Cargo.toml --target-dir "$OUT/improve-proto-target" # MIND Hub's protocol and its vectors (100003-APP-0145)
(cd improve/proto && cargo build --quiet --release --target x86_64-unknown-none --target-dir "$OUT/improve-proto-target") # and still no_std, as MIND Core's programs link it
cargo test --quiet --manifest-path mmp/Cargo.toml --target-dir "$OUT/mmp-target" # the micro-messenger's mmp/1 protocol and decoder fuzzing (950-COM-0001)
(cd mmp && cargo build --quiet --release --target x86_64-unknown-none --target-dir "$OUT/mmp-target") # and still no_std, as MIND Core's msg links it
# The Ryzen GPU's compute (178-DRV-0128): gfx9_compute stays no_std, and its kernels, built by rustc's own AMDGPU target
# for gfx90c, are read by its loader and dispatched through a model of the CP.
cargo build --quiet --release --manifest-path gfx9_compute/Cargo.toml --target x86_64-unknown-none --target-dir "$OUT/gfx9-target"
scripts/gpu_kernels.sh "$OUT/gpu-kernels"
rustc --edition=2021 --test tests/gfx9_kernels_host.rs -o "$OUT/gfx9-kernels-tests"
MIND_GPU_KERNELS="$OUT/gpu-kernels" "$OUT/gfx9-kernels-tests"
cargo test --quiet --manifest-path a64/Cargo.toml --target-dir "$OUT/a64-target" # the A64 user-mode emulator for the browser's kernel: its exits, faults and page-table walk, and the same work native and emulated (215-PRT-0016)
cargo test --quiet --manifest-path wasm_machine/Cargo.toml --target-dir "$OUT/wasm-machine-target" # the page's devices for the browser's kernel: PCI configuration, the PL031, virtio-input's events into a driver's buffers (215-PRT-0017)
cargo test --quiet --manifest-path marain/Cargo.toml --target-dir "$OUT/marain-target" # Marain M0-M2 host bench: parser, checker, canonical CodeID and reference evaluator (400-MRN-0002 to 0004)
cargo test --quiet --manifest-path passlock/Cargo.toml --target-dir "$OUT/wpa-target" # the device key under a passphrase, Argon2id against RFC 9106 (308-NET-0055)
cargo test --quiet --manifest-path ownkeys/Cargo.toml --target-dir "$OUT/wpa-target" # a program's own keys: RFC 9580's samples and GnuPG's (261-NET-0143)
cargo test --quiet --manifest-path nnpkg/Cargo.toml --target-dir "$OUT/nnpkg-target" # nnd's package checks and clients on NRL's pinned model (262-APP-0112)
cargo test --quiet --manifest-path tests/network_budget/Cargo.toml --target-dir "$OUT/network-budget-target" # the deadlines (550-NET-0031) and a listening port's backlog (110-NET-0052, tests/listen_host.rs)
cargo test --quiet --manifest-path tests/tls_exporter/Cargo.toml --target-dir "$OUT/tls-exporter-target" # the TLS service's exporter against OpenSSL's (111-NET-0073)
cargo test --quiet --manifest-path tests/nts/Cargo.toml --target-dir "$OUT/nts-target" # timed's NTS: AES-SIV against RFC 5297, NTS-KE, the fields, the parsers fuzzed (111-NET-0075)
cargo test --quiet --manifest-path bt_host/Cargo.toml --target-dir "$OUT/bt-host-target" # the Bluetooth host stack: links, L2CAP, pairing, SDP, AVDTP, SBC, HID, LE (700-BLT-0005 to 0009); tests/bt_h4_host.rs, the UART transport (100004-BLT-0016)
cargo test --quiet --manifest-path linkproto/Cargo.toml --target-dir "$OUT/linkproto-target" # the link protocol (800-LNK-0001)
cargo test --quiet --manifest-path tools/mindlink/Cargo.toml --target-dir "$OUT/linkproto-target" # its Linux end and effector485, over a pty and TCP (800-LNK-0004, 0011)
cargo test --quiet --manifest-path tools/httpd/Cargo.toml --target-dir "$OUT/httpd-target" # the release server: the layout, ranges, limits, the log (110-NET-0066)
cargo test --quiet --features test-hooks --manifest-path tools/httpd/Cargo.toml --target-dir "$OUT/httpd-target" --lib --test hooks # its test hooks (110-NET-0068)
cargo test --quiet --manifest-path tools/mindhub/Cargo.toml --target-dir "$OUT/httpd-target" # MIND Hub's separate server: its state, journal, API, pages and the conformance suite, on loopback and TLS (100003-APP-0146)
cargo test --quiet --manifest-path improve/host/Cargo.toml --target-dir "$OUT/httpd-target" # improve on a host: every command against a hub on loopback (100003-APP-0150)
cargo test --quiet --manifest-path tools/msgd/Cargo.toml --target-dir "$OUT/httpd-target" # the micro-messenger server: store crash-cuts, limits, Ed25519 sessions, SSE and TLS (950-COM-0002)
cargo test --quiet --manifest-path tools/mbuildd/Cargo.toml --target-dir "$OUT/httpd-target" # the target build & 351 release server: version transition, HMAC auth, confinement and TLS (650-DEV-0014)
cargo test --quiet --manifest-path tools/mrc/Cargo.toml --target-dir "$OUT/mrc-target" # Stage 4 deterministic native Rust-subset compiler & static-PIE ELF64 linker host CLI (650-DEV-0022)
(cd mrc && cargo build --quiet --release --no-default-features --target x86_64-unknown-none --target-dir "$OUT/mrc-target") # and still no_std, as MIND Core's mrc.elf links it
# The multi-device firmware's logic: frames between the boards, credits, control commands, the LED (800-LNK-0005).
cc -std=c11 -Wall -Wextra -Werror -O1 -o "$OUT/rp2-link-tests" devices/rp2-link/tests/host_test.c devices/rp2-link/src/bridge.c devices/rp2-link/src/control.c devices/rp2-link/src/led.c
"$OUT/rp2-link-tests"
# The SSH client against OpenSSH's server, which its tests start on 127.0.0.1 (351-NET-0026): needs openssh-server.
cargo test --quiet --manifest-path ssh/Cargo.toml --target-dir "$OUT/ssh-target"
# The server's role against OpenSSH's client (ssh, scp, sftp), and its fuzz target (112-NET-0071).
cargo test --quiet --features server --manifest-path ssh/Cargo.toml --target-dir "$OUT/ssh-target" --test server_openssh --test server_fuzz --test keys --test line
fi
if files; then
# wm's aquarium crosses 10 000 segments and eight hours of its clock: optimized, its checks of overflow and assertions
# kept (000-APP-0171).
rustc --edition=2021 -O -C debug-assertions=on --test tests/aquarium_host.rs -o "$OUT/aquarium-tests"
"$OUT/aquarium-tests"
# The store's tests seal every record and time 100 000 puts: optimized, its checks of overflow and assertions kept (308-STO-0021).
rustc --edition=2021 -O -C debug-assertions=on --test tests/blockstore_host.rs -o "$OUT/blockstore-tests"
"$OUT/blockstore-tests"
# The journal's tests append 1000 entries, each published after the store's walk of the whole chain: optimized, its
# checks of overflow and assertions kept, they take seconds, not a minute (312-STO-0034).
rustc --edition=2021 -O -C debug-assertions=on --test tests/journal_host.rs -o "$OUT/journal-tests"
"$OUT/journal-tests"
# The index's tests search every word of journals of hundreds of entries, each answer checked against the journal and
# each word scanned too: optimized, its checks of overflow and assertions kept, 4 s rather than 44 (312-STO-0035).
rustc --edition=2021 -O -C debug-assertions=on --test tests/index_host.rs -o "$OUT/index-tests"
"$OUT/index-tests"
# The vector index's tests score every vector of journals of hundreds of embeddings for each query, also by the exact
# scan: optimized, its checks of overflow and assertions kept, 1 s rather than 13 (312-STO-0047).
rustc --edition=2021 -O -C debug-assertions=on --test tests/vector_host.rs -o "$OUT/vector-tests"
"$OUT/vector-tests"
# The voice tests synthesize and recognize ~1000 phrases and time recognition: optimized, as the system is.
rustc --edition=2021 -O --test tests/voice_host.rs -o "$OUT/voice-tests"
"$OUT/voice-tests"
python3 tests/idl_test.py
python3 tests/check_a53_test.py # the Cortex-A53 erratum 843419 found in an aarch64 program, and the option that parts it (000-KRN-0454)
python3 tests/land_test.py # the landing queue's requests, plan and candidate (AGENTS.md, section 4)
python3 tests/link_update_test.py # an update through the link: what goes over the cable, the log followed (351-KRN-0141)
python3 tests/kernel_budget_test.py
python3 scripts/kernel_budget.py # the kernel's size against kernel/size-budget.json (850-KRN-0145)
python3 tests/font_test.py
python3 tests/manifest_test.py
python3 tests/release_test.py
python3 tests/boot_slots_test.py # the suites' images with slots hold their files and room to stage a release (000-UPD-0057)
python3 tests/qemu_trial_test.py # a trial boot's confirmation read from the console's log (000-KRN-0210)
python3 tests/mcopy_test.py # every mcopy out of an image passes -n, so none asks on a terminal (000-KRN-0384)
python3 tests/qemu_stuck_test.py # a wait that ran out keeps the CPUs' registers (000-KRN-0214)
python3 tests/qemu_firmware_test.py # an aarch64 machine whose firmware stopped is started once more (000-KRN-0479)
python3 tests/app_package_test.py
python3 tests/test_usb_writer.py
python3 tests/boot_switch_test.py
python3 tests/mac_startup_disk_test.py # an Intel Mac's startup disk from macOS Recovery (800-LNK-0029)
python3 tests/build_and_write_args_test.py # the writer's --mode= refusals (751-LNK-0030), --machine, --old-disk and --list-machines (801-LNK-0046), --board (100004-MOB-0011), --effector-from (100004-LNK-0055), a board's card kept and --effector-allow against the gateway's parser (100004-LNK-0057)
bash tests/build_and_write_keep_test.sh # a damaged old disk never erases what the writer kept (800-LNK-0036)
bash tests/build_and_write_machines_test.sh # each machine's settings kept by its identity, put on any new disk (801-LNK-0046), a board's own kind (100004-LNK-0057)
python3 tests/gate_test.py
python3 tests/gate_suites_test.py # every QEMU suite is run by a group, or named with the reason why not (000-ASR-0018)
python3 tests/build_jobs_test.py
python3 tests/mirror_test.py
python3 tests/usb_image_test.py
python3 tests/board_image_test.py # a device's card from its catalog entry: the partitions moved past its firmware (100004-MOB-0001, 352-MOB-0010)
python3 tests/board_stage1_test.py # stage 1's criteria from a board's console, on QEMU's recorded consoles and stand-ins of its sources (100004-MOB-0012)
python3 tests/make_iso_test.py # the hybrid installer ISO: one boot volume for El Torito and the MBR (352-UPD-0047)
python3 tests/media_test.py
python3 tests/effector_server_test.py
python3 tests/rtl8168_probe_test.py
python3 tests/rtl8852be_fetch_test.py
python3 tests/rtl8852be_probe_test.py

python3 tests/rtw89_phy_tables_test.py
python3 tests/rtw89_dack_tables_test.py

python3 tests/rtw89_power_tables_test.py

python3 tests/rtw89_iqk_tables_test.py
python3 tests/rtw89_dpk_tables_test.py
python3 tests/rtw89_tssi_tables_test.py
python3 tests/regdb_test.py
rustc --edition=2021 --test tests/regdb_host.rs -o "$OUT/regdb-tests"
"$OUT/regdb-tests"
rustc --edition=2021 --test tests/rtw89_station_filter_host.rs -o "$OUT/rtw89-station-filter-tests"
"$OUT/rtw89-station-filter-tests"
rustc --edition=2021 --cfg rtw89_service --test tests/rtw89_service_host.rs -o "$OUT/rtw89-service-tests"
"$OUT/rtw89-service-tests"
rustc --edition=2021 --cfg 'feature="alloc"' --test tests/hostname_host.rs -o "$OUT/hostname-tests" # the machine's name (000-KRN-0180)
"$OUT/hostname-tests"
fi
