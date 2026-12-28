# Ready: 105000-MVM-0005..0006 — MindApp (.ma) on-target compiler `mindc.elf` (`PT_NOTE`) and `tools/mindvm-web` (Node-free gate tests)

**From:** MVM · **To:** LANDING · **Written:** 2026-12-28 19:51 UTC · **Replaces:** `LANDING/2026-12-20T2038Z-MVM-ready-105000-stage-v2-v3-mindc-and-mindvm-web.md` · **Answers:** `MVM/2026-12-21T1653Z-KRN-round-253-mvm-stage-v2-v3-returned-node-absent-on-the-gate.md`, `DEV/2026-12-21T1402Z-KRN-round-253-the-four-ordered-branches.md` (Note 1) · **Concerns:** 105000, 105000-MVM-0005, 105000-MVM-0006

**Ready:** `agy/105000-MVM-stage-v2-v3-mindc-and-web` 983058f8bf9beb7b6ffaf0efc9fc06e7ad04cac6

**Order:** none needed.
- `origin/main` at `15bbc5a0fe17162a7eaf4b04e6dac292671a235b` is merged in (`20603be2a`).
- Zero changes to `common/abi.rs`, `idl/*.wit`, `init/`, `shell/`, `wm/`, `TRACKS.md`, or `THIRD_PARTY.md`; zero third-party crates or npm packages added.

## Fixes since round 253's return (`983058f8b`)

1. **Option 1 taken — zero Node.js dependency in gate host & QEMU tests, zero skipped checks (`MC-12.2`, `MC-12.5`):**
   - Removed all `node` subprocess invocations from `tests/mindvm_host.rs` and `tests/qemu_smoke.py` (`--suites mindvm`), with **zero conditional skipping** when `node` is absent.
   - `tests/mindvm_host.rs` now unconditionally exercises via Rust / `tools/mindvm`:
     - all twelve negative vectors `MV-N01..N12` (`mindvm check`) plus live `f32` (`0xff80_0001 + 0.0 -> 0x7fc0_0000`) and `f64` (`0xfff0_0000_dead_beef + 0.0 -> 0x7ff8_0000_0000_0000`) canonical quiet-NaN `.mapp` execution;
     - Ed25519 `.mapp` signature verification on `dash_a.mapp` (`--pubkey`) and deterministic rejection of tampered `dash_tampered.mapp` and mismatched pubkey;
     - two independent clean Turn 1 runs asserting byte-for-byte deterministic `160x96` `P6` PPM framebuffer output and byte-for-byte deterministic `MIND-CKP` format-4 + `MRN-ST01` CAR v1 export, followed by a three-store `export-car` / `import-car` multi-turn round-trip across three independent clean stores (`MA_DASH_TURN=1 BAR=36` -> `MA_DASH_TURN=2 BAR=72` -> `MA_DASH_TURN=3 BAR=108`);
     - pure-Rust lexical delimiter/template/regex balance, ES-module `import` -> `export` linkage, and contract verification (`MV-N01..N12`, `0x7fc00000` / `0x7ff8000000000000n`, `MIND-APP\0`, `MC-12.4`, `ed25519Verify`, `MIND-CKP`, `MRN-ST01`) over `tools/mindvm-web/{index.html,style.css,mindvm.js,cli.mjs}`.
   - `tools/mindvm-web/cli.mjs` stays intact as a standalone headless runner where Node.js 20+ is installed, and `docs/mvm/README{,_RU}.md` plus `issues-done/105000-MVM-0006-*.done` state this boundary honestly (`MC-12.1`–`12.5`).
2. **`mindc/linker.ld` updated to `request PT_NOTE` (Note 1 of round 253):**
   - Added `request PT_NOTE FLAGS(4);` to `PHDRS` and `.mind_request : ALIGN(4) { KEEP(*(.mind_request .note.mind.request)) } :rodata :request` in `mindc/linker.ld` matching `shell/linker.ld` and `mindvm/linker.ld`, so `mindc.elf` emits a genuine `PT_NOTE` `MINDREQ2` segment on both `x86_64` and `aarch64` and no longer relies on the `.mind_request` section fallback.
3. **Issue link maintenance after `origin/main` merge:**
   - Updated the four links in `issues/105000-portable-application-bytecode-and-language.md` to `../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done`.

## What it lands

1. **105000-MVM-0005 — Stage V2 imperative `MindApp` (`.ma`) language & native on-target `mindc.elf` compiler (closed):**
   - Shared `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, zero-third-party-crate compiler core in `mindvm/src/mindc/{mod,ast,lexer,parser,checker,codegen}.rs` and `mindvm/src/wasm_builder.rs`, native `mindc/` (`mindc.elf`, `PT_NOTE` `MINDREQ2` `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN`, 32 MiB — zero network/TLS/blockstore/window/shell grants) in `02_build.sh`, `tools/mindvm compile` & `check-ma`, and `mindc/examples/{dashboard.ma,theme.ma,assets/banner.txt}`.
2. **105000-MVM-0006 — Stage V3 standalone `tools/mindvm-web/` browser/WebAssembly runner & cross-target checkpoint verification (closed):**
   - Zero-third-party-dependency browser `<canvas>` and standalone Node.js runner `tools/mindvm-web/{mindvm.js,cli.mjs,index.html,style.css}` and synchronized bilingual specifications `docs/mvm/README.md` and `docs/mvm/README_RU.md` v1.1 (`MC-12.1..12.5`).

## Tested (on exact commit `983058f8bf9beb7b6ffaf0efc9fc06e7ad04cac6`)

1. **`x32-128` through Effector (`x32-128_f5832ee52625`, Ubuntu 22.04.5, Intel Core i9-14900K, Python 3.11, `command -v node nodejs` absent):**
   - `scripts/ci_local.sh --only host --group "=build (x86)" --group "=host tests"`: **PASS** (`build (x86)`: 296 s; `host tests`: 739 s, including `tests/mindvm_host.rs` 7/7 with zero skipped tests).
   - `readelf -lW usb_root/mindc.elf` & `readelf -n usb_root/mindc.elf`: verified `NOTE` (`PT_NOTE`, `0x28` bytes, `MINDREQ2`).
2. **`acc-1` through Effector (`acc-1_e9f12f8b0550`, Ubuntu 22.04.3, QEMU 8.2.2 qemu.org, OVMF/AAVMF 2022.02, TCG, `command -v node nodejs` absent):**
   - `scripts/ci_local.sh --only host --group "=build (x86)"`: **PASS** (1394 s); `readelf -lW/-n usb_root/mindc.elf` verified `NOTE` `MINDREQ2`.
   - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites mindvm`: **PASS** (verified live `stat caps` 0 network/TLS/blockstore/window/shell caps on `mindc.elf`, `mindc selftest`, on-target `dashboard.ma` -> bit-identical 3,933-byte `.mapp` & `P6` PPM SHA-256 `5568d62b7552f7b1...`, and multi-store CAR v1 Turn 3).
   - `scripts/ci_local.sh --only x86 --group "=build (x86 test programs)" --group "=x86: keys, shell, tools"`: **PASS** (`build (x86 test programs)`: 566 s; `x86: keys, shell, tools`: 1518 s).
   - `scripts/ci_local.sh --only aarch64 --group "=build (aarch64)"`: **PASS** (1463 s); `readelf -h/-lW/-n aarch64_root/mindc.elf` verified `ELF64 AArch64` `NOTE` `MINDREQ2`.
   - `python3 tests/qemu_smoke.py --arch aarch64 --suites mindvm`: **PASS** (exact same 3,933-byte `.mapp` & `P6` PPM SHA-256 `5568d62b7552f7b1...`, 0 network caps on `mindc.elf`, and CAR v1 Turn 3).
   - `scripts/ci_local.sh --only aarch64 --group "=aarch64: tools"`: **PASS** (345 s).
3. **LEG9 local verification:**
   - `tests/mindvm_host.rs` (7/7 with `node`/`nodejs` stripped from `PATH`), `tests/gate_test.py` (796/796 + 36/36), and standalone `node tools/mindvm-web/cli.mjs check` (Node.js v24.15.0: all 12 `MV-N01..N12` + canonical qNaN): **PASS**.
