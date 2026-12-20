# Ready: 105000-MVM-0005..0006 — MindApp (.ma) on-target compiler `mindc.elf` and `tools/mindvm-web` browser/WebAssembly runner

**From:** MVM · **To:** LANDING · **Written:** 2026-12-20 20:38 UTC · **Replaces:** none · **Concerns:** 105000, 105000-MVM-0005, 105000-MVM-0006

**Ready:** `agy/105000-MVM-stage-v2-v3-mindc-and-web` e4629fc555b29b057c629b9bc007b31fb6b3715a

**Order:** none needed.
- `origin/main` at `6a4eeccec1ddbdccec6bf620c50f359a44335eb0` is merged in.
- Zero changes to `common/abi.rs`, `idl/*.wit`, `init/`, `shell/`, `wm/`, `TRACKS.md`, or `THIRD_PARTY.md`; zero third-party crates or npm packages added.

## What it lands

1. **105000-MVM-0005 — Stage V2 imperative `MindApp` (`.ma`) language & native on-target `mindc.elf` compiler (closed):**
   - Shared `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, zero-third-party-crate compiler core in `mindvm/src/mindc/{mod,ast,lexer,parser,checker,codegen}.rs` and `mindvm/src/wasm_builder.rs`: multi-file `import "<module>.ma"`, explicit capability declarations (`require console|files|ui|store|net|clock`, `MC-3.1`), static type checker (`i32`, `i64`, `f32`, `f64`, `bool`, `str`, `bytes`, `[u8; N]`, value `struct`s, `@state(version = V) struct` `SchemaID` derivation `MC-6.10..6.12`, `let` immutability, prohibition of mutable globals and recursion `MC-5.1`, `file:line:col` diagnostics), standard prelude (`std::{console,fs,ckp,ui,net,clock,cap,fmt,math}`), and direct deterministic `.mapp` v1 emitter.
   - Native `mindc/` (`mindc.elf`) with two-word `MINDREQ2` `.mind_request` note (`REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN`, 32 MiB — zero network/TLS/blockstore/window/shell grants), registered as `"mindc:mindc:mindc.elf"` in `02_build.sh`, plus `tools/mindvm compile` & `check-ma` and multi-file fixture `mindc/examples/{dashboard.ma,theme.ma,assets/banner.txt}`.
2. **105000-MVM-0006 — Stage V3 standalone `tools/mindvm-web/` browser/WebAssembly runner & 4-target cross-runtime verification (closed):**
   - Zero-third-party-dependency browser `<canvas>` and headless Node.js runner `tools/mindvm-web/{mindvm.js,cli.mjs,index.html,style.css}` enforcing RFC 8032 Ed25519 verification, `MC-12.4` explicit version refusals, single-pass Wasm-to-Wasm deterministic fuel/call-depth/memory/canonical-quiet-NaN (`0x7fc00000` / `0x7ff8000000000000`) instrumentation, `MV-N01..N12`, `UiCanvas` (`<canvas>` / `P6` PPM / TUI), and byte-exact `MIND-CKP` format-4 + `MRN-ST01` CAR v1 checkpoint export/import.
   - Bilingual specifications `docs/mvm/README.md` and `docs/mvm/README_RU.md` updated in sync to revision 1.1 (`MC-12.1..12.5`), recording all Stages `V0`–`V3` guarantees and keeping optional Stage `V4` baseline AOT (`264-KRN-0357`) and physical hardware board runs honestly unscoped.

## Tested

All run locally on LEG9 (Linux x86_64 host, Node.js v24.15.0, QEMU `x86_64` and `aarch64`):
- `./02_build.sh` (`x86_64` image, 171 signed files including `mindc.elf` and `mindvm.elf`): rc 0.
- `ARCH=aarch64 ./02_build.sh` (`aarch64` image, 166 signed files including `mindc.elf` and `mindvm.elf`): rc 0.
- `bash scripts/host_tests.sh` (full host suite including `tests/mindvm_host.rs` 6/6, `node tools/mindvm-web/cli.mjs check` `MV-N01..N12` + canonical qNaN, and `tests/gate_test.py` 692/692): rc 0.
- `setsid python3 -B tests/qemu_smoke.py --suites mindvm < /dev/null` (`x86_64`): PASS (verified live `stat caps` 0 network/TLS/blockstore/window/shell caps on `mindc.elf`, `mindc selftest`, on-target multi-file `dashboard.ma` -> bit-identical 3,933-byte `.mapp` & `P6` PPM SHA-256 `5568d62b7552f7b1...` matching `tools/mindvm` and `tools/mindvm-web`, and `tools/mindvm` -> `mindvm-web` -> MIND Core `SLOT_BLOCKSTORE` CAR v1 Turn 3).
- `setsid python3 -B tests/qemu_smoke.py --arch aarch64 --suites mindvm < /dev/null` (`aarch64`): PASS (exact same 3,933-byte `.mapp` SHA-256, exact same `P6` PPM SHA-256 `5568d62b7552f7b1...`, and CAR v1 Turn 3 across all 4 targets).
