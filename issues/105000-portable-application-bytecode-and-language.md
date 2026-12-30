# 105000 — Portable application bytecode (`mindvm`, `.mapp`) and imperative on-target application language (`MindApp`, `mindc`)

**Type:** main task, runtime and compiler (`mindvm/`, `mindc/`, `tools/mindvm/`, `tools/mindvm-web/`, `docs/mvm/`) · **Owner:** `MVM` (`agy/MVM-bytecode`, opened 2026-12-13) · **Priority:** P2 · **Status:** open (2026-12-13) · **Blocked by:** — (stages V0–V3 run on current ABI 46; optional stage V4 install-time baseline AOT waits for [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done)) · **Roadmap:** tracks E (component runtime) and G (user services); [RFC 002](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md) ([RU](../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md)) · **Constitution:** MC-3.1, MC-3.7, MC-5.1, MC-6.10–6.12, MC-11.1, MC-11.5, MC-12.1–12.5

## Problem

1. **Cross-platform user applications currently require per-ISA native builds.** Every user-space program on MIND Core today ships as a separate `#![no_std]` static-PIE `.elf` (~240 KiB per architecture for `x86_64` and `aarch64`), cannot execute unmodified on Linux, Windows, macOS, or in a browser (for instance, as an instant preview on MIND Hub), and requires a full host `rustc` + LLVM toolchain (`02_build.sh` or `mbuildd`) to compile.
2. **Marain (`RFC 001`) targets formal policy and cognitive supervision, not everyday imperative UI/application authoring.** Marain M0–M6 provides a minimal functional language and a 2,254-LOC `#![forbid(unsafe_code)]` WebAssembly component runtime, but deliberately omits floating-point arithmetic, imperative object/interface ergonomics, and rich application host bindings (`wm` windows, VFS scopes, HTTPS).
3. **A classical JVM is unsuitable for MIND Core.** Runtime JIT (`RWX` memory), a shared multithreaded heap with a global stop-the-world garbage collector, runtime reflection, and ambient I/O (`java.io.*`) violate `MC-3.1`, `MC-5.1`, and `MC-11.1` and carry an unacceptable TCB.

As specified in [RFC 002](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md), MIND Core needs a **strictly additive** portable application layer — keeping `#![no_std]` Rust static-PIE `.elf` builds (`02_build.sh`, `mbuild`) and `ports/` completely intact as the OS foundation — consisting of:
- **Path A (`MindVM` + `.mapp` v1):** a shared capability-sandboxed bytecode VM and single-file package format running identically on MIND Core (`x86_64`, `aarch64`), Linux, Windows, macOS, and web browsers;
- **Path B (`MindApp` `.ma` + `mindc`):** a familiar statically typed, interface-oriented imperative language with deterministic `ARC` + scoped arenas, zero `null`, zero reflection, zero ambient I/O, and a zero-dependency `#![no_std]` compiler (`mindc.elf`) that compiles `.ma -> .mapp` directly on MIND Core in milliseconds.

## Plan

Split into numbered `105000-MVM-MMMM` tasks along the five stages of [RFC 002 §6](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md):

1. **Stage V0 — Binary & interface contracts (`105000-MVM-0001`):**
   - Pin `.mapp` v1 container layout (`"MIND-APP\0"`, `major = 1, minor = 0`, explicit version refusal `MC-12.4`), `mind.wasm.component` v1.1 (`core-det` + `app-fp` canonical-NaN float rules), `mind:app@1.0` WIT contracts (`console`, `fs`, `store`, `net`, `ui`, `clock`), and negative test catalog `MV-N01..N12` in `docs/mvm/` (`EN` + `RU`).
2. **Stage V1 — Path A portable runtime (`105000-MVM-0002..0004`):**
   - `mindvm_core` (`#![no_std]`, `#![forbid(unsafe_code)]`): single-pass validator, WASI rejection, pre-decoded 64-bit fast bytecode IR, canonical-NaN `f32`/`f64`, instruction fuel / memory page / call-depth quotas, unforgeable `(generation << 32) | slot` host handle table, and `MIND-CKP` format-4 `SchemaID` state commits;
   - Native `mindvm/` (`mindvm.elf`) on MIND Core (`x86_64` and `aarch64`) bound to `SLOT_FILE` scopes, `SLOT_BLOCKSTORE`, `SLOT_NETWORK`/`SLOT_TLS`, and `wm` / `mind::tui`;
   - Host `tools/mindvm/` runner for Linux, Windows, and macOS (default-deny CLI sandbox with `--dir`, `--store`, `--net`, `--ui window|tui|headless`, `pack`/`unpack`/`verify`, and bidirectional CAR checkpoint migration with MIND Core);
   - Guest `.mapp` SDK for `#![no_std]` Rust (`wasm32-unknown-unknown`), C, and Marain components.
3. **Stage V2 — Path B `MindApp` language & native on-target compiler (`105000-MVM-0005..0008`):**
   - Lexer, parser, name resolver, and static checker (`struct`/`class`, `interface` vtables, `enum` + exhaustive `match`, monomorphized generics `<T>`, compile-time `T?` null-safety, `Result<T, E>` + `?`, prohibition of `static var` and ambient authority `MC-3.1`);
   - Deterministic `ARC` + `weak<T>` + `Arena.scope` lowering into `mind.wasm.component` v1.1 and `@state` -> `MRN-ST01` `SchemaID` derivation;
   - Standard library `std.{core,collections,fmt,json,fs,store,net,ui}`;
   - Native `#![no_std]` `mindc/` (`mindc.elf`) and `tools/mindc`, compiling `.ma -> .mapp` directly inside MIND Core on `x86_64` and `aarch64` without `mbuildd` or network access.
4. **Stage V3 — Browser runner, host bundler, OS & agent integration (`105000-MVM-0009..0011`):**
   - `tools/mindvm-web/` zero-install browser runner (HTML5 `<canvas>` + `IndexedDB`/OPFS over standard browser `WebAssembly.instantiate`) and `mindvm bundle` single-file native executable packager;
   - Requests to `APP` and `UPD` (if needed) for direct `.mapp` launch in `shell` / `wm` and syntax support in `edit`; on-device `.ma -> mindc -> mindvm` sandboxed tool synthesis in `agent`;
   - End-to-end user-facing `.mapp` application verified identically on MIND Core (`x86_64`, `aarch64`), host `tools/mindvm`, and `mindvm-web`.
5. **Stage V4 — Optional install-time baseline AOT (`105000-MVM-0012`, later):**
   - Single-pass `Wasm -> x86_64 / aarch64` baseline AOT cache keyed by `BuildKey`, mapping verified code `RW -> RX` under `W^X` after [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done) lands, checked by differential fuzzing against the `V1` `#![forbid(unsafe_code)]` interpreter.

## Acceptance criteria

- [x] Native `02_build.sh`, `mbuild`, and `ports/` pipelines remain untouched in role and guarantees; `mindvm` and `mindc` operate strictly as unprivileged user-space programs (`MC-3.1`, `MC-11.1`, `105000-MVM-0003`, `105000-MVM-0005`).
- [x] All negative vectors `MV-N01..N12` (implicit WASI import, forged/stale/revoked handles, fuel/memory/stack exhaustion, non-canonical NaN inputs, unknown `.mapp` major/minor versions `MC-12.4`, `..`/symlink directory escape) are deterministically refused on `mindvm.elf`, `tools/mindvm`, and `tools/mindvm-web` (`105000-MVM-0002..0006`).
- [x] One identical `.mapp` binary executes without recompilation on MIND Core `x86_64`, MIND Core `aarch64`, host `tools/mindvm`, and `mindvm-web` (producing byte-identical `P6` PPM UI framebuffer output), and a `MIND-CKP` format-4 `SchemaID` state checkpoint saved on host `tools/mindvm` / `mindvm-web` restores cleanly on MIND Core (and vice versa, `105000-MVM-0004`, `105000-MVM-0006`).
- [x] `mindc.elf` compiles a multi-file `.ma` UI/storage application into a verified `.mapp` directly inside MIND Core in QEMU (`x86_64` and `aarch64`) with zero network access (`stat caps`), and `mindvm.elf` runs the resulting `.mapp` within declared fuel and memory budgets (`105000-MVM-0005`).
- [x] Bilingual documentation (`docs/mvm/README.md` and `README_RU.md`) and explicit non-attestation boundaries (`MC-12.1`–`12.5`) record what is tested and what remains unimplemented (including deferred optional Stage V4 AOT, `105000-MVM-0001`, `105000-MVM-0006`).

## Progress

- **2026-12-13 — Stages `V0` and `V1` completed (`Path A: MindVM + .mapp v1`):**
  - [105000-MVM-0001](../issues-done/105000-MVM-0001-stage-v0-spec-and-negative-catalog.done): Authored bilingual Stage `V0` specifications ([docs/mvm/README.md](../docs/mvm/README.md), [docs/mvm/README_RU.md](../docs/mvm/README_RU.md)) pinning `.mapp` v1 sections `0x01`–`0x04`, `"MIND-BUNDLE\0"` 60-byte self-executing trailer, `MC-12.4` version refusals, `mind.wasm.component` v1.1 (`core-det` `1.0` + `app-fp` `1.1` canonical quiet-NaNs `0x7fc0_0000` / `0x7ff8_0000_0000_0000` + WASI prohibition), `mind:app@1.0` `(generation << 32) | slot` capability descriptors, `MV-N01`..`MV-N12`, and `MC-12.1`–`12.4` boundaries.
  - [105000-MVM-0002](../issues-done/105000-MVM-0002-mindvm-core-and-mapp-v1-codec.done): Implemented `mindvm_core` (`mindvm/src/`, `#![no_std]` + `alloc`, `100%` `#![forbid(unsafe_code)]`, zero third-party crates): `.mapp` v1 codec, first-party SHA-512 + RFC 8032 Ed25519 verifier, soft-float-safe IEEE-754 `f32`/`f64` engine with canonical quiet-NaN normalization, single-pass Wasm 1.0 validator -> 8-byte `FastOp` pre-decoder, `(generation << 32) | slot` `HostCapTable`, 2D `UiCanvas` (`P6` PPM + TUI), `MRN-ST01` + `MIND-CKP` format-4 checkpoint session + CAR v1 bridge, and `WasmModuleBuilder`.
  - [105000-MVM-0003](../issues-done/105000-MVM-0003-native-mindvm-elf-on-mind-core.done): Shipped native `mindvm.elf` (`mindvm/`, `02_build.sh`, `scripts/build_aarch64.sh`) on MIND Core `x86_64` and `aarch64` (`REQUEST_CONSOLE | REQUEST_FILES | REQUEST_BLOCKSTORE | REQUEST_NETWORK | REQUEST_TLS | REQUEST_OWN`, subcommands `info`, `verify`, `run`, `export-car`, `import-car`, `check`, `bench`).
  - [105000-MVM-0004](../issues-done/105000-MVM-0004-host-runner-sdk-and-cross-os-verification.done): Shipped cross-platform host runner `tools/mindvm` (default-deny `--dir`/`:ro`/`..`/symlink sandbox, `pack`/`unpack`/`info`/`verify`/`run`, `export-car`/`import-car`, `bundle` single-file self-executing binary, 100% offline `build-rust` targeting `wasm32v1-none`), `#![no_std]` Rust guest SDK (`mindvm/sdk/mind_app_sdk.rs`), offline host test suite `tests/mindvm_host.rs`, and QEMU `--suites mindvm` in `tests/qemu_smoke.py` verified on both `x86_64` and `aarch64` (honest boundary per `MC-12.1`–`12.2`: host and QEMU tests verify the stated configurations only and are not formal proofs or hardware board runs).
- **2026-12-20 — Stages `V2` and `V3` completed (`Path B: MindApp .ma + mindc.elf` and `tools/mindvm-web`):**
  - [105000-MVM-0005](../issues-done/105000-MVM-0005-mindapp-language-and-on-target-mindc.done): Implemented `#![no_std]`, `#![forbid(unsafe_code)]` imperative `MindApp` (`.ma`) multi-file compiler (`mindvm/src/mindc/`), native on-target `mindc.elf` (`mindc/`, `MINDREQ2` `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN` — zero network/TLS/blockstore/window/shell capabilities verified by live `stat caps` in QEMU on `x86_64` and `aarch64`), `tools/mindvm compile` & `check-ma`, and multi-file application `mindc/examples/{dashboard.ma,theme.ma,assets/banner.txt}`.
  - [105000-MVM-0006](../issues-done/105000-MVM-0006-mindvm-web-and-cross-runtime-checkpoints.done): Implemented zero-dependency browser `<canvas>` & Node.js runner `tools/mindvm-web/` (`mindvm.js`, `index.html`, `style.css`, `cli.mjs`) with pure-JS Ed25519 verification, single-pass Wasm deterministic fuel/depth/memory/canonical-qNaN instrumentation, `MV-N01..N12` enforcement, byte-identical `P6` PPM UI framebuffer parity across all four targets (`tools/mindvm`, `tools/mindvm-web`, MIND Core `x86_64` QEMU, MIND Core `aarch64` QEMU), bidirectional `MIND-CKP` format-4 CAR v1 checkpoint migration, and updated bilingual specifications ([docs/mvm/README.md](../docs/mvm/README.md), [docs/mvm/README_RU.md](../docs/mvm/README_RU.md)).
  - **Remaining optional / deferred follow-ups (`MC-12.1`–`12.3`):** All five core acceptance criteria for Stages `V0`–`V3` are met on Linux host and QEMU (`x86_64` and `aarch64`; physical hardware board runs are not claimed). Main task `105000` stays open only for optional Stage `V4` install-time baseline AOT (`105000-MVM-0012`, blocked on [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done)) and optional cross-track `APP`/`UPD`/`AGT` convenience hooks (`shell`/`wm` `.mapp` alias, `edit` `.ma` syntax, `agent` synthesis wrapper).

## Related

- [RFC 002 — MindVM and MindApp v0.1](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md) ([RU](../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md))
- [RFC 001 — Marain v0.4](../constitution/EN/RFC_001_Marain_v0.4.md) and main tasks `400`–`404` (`MRN`)
- [650](650-building-on-the-target.md) — on-target development (`DEV`)
- [260](260-ai-agents-on-the-platform.md) — on-platform coding agent (`AGT`)
- [100003](100003-mind-hub-requests-conversation-check-and-updates.md) — MIND Hub (`APP`)
- [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done) — `W^X` protection changes (`RW -> RX`) required only for optional Stage V4 baseline AOT
