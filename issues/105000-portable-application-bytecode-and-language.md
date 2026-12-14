# 105000 — Portable application bytecode (`mindvm`, `.mapp`) and imperative on-target application language (`MindApp`, `mindc`)

**Type:** main task, runtime and compiler (`mindvm/`, `mindc/`, `tools/mindvm/`, `tools/mindvm-web/`, `docs/mvm/`) · **Owner:** `MVM` (`agy/MVM-bytecode`, opened 2026-12-13) · **Priority:** P2 · **Status:** open (2026-12-13) · **Blocked by:** — (stages V0–V3 run on current ABI 46; optional stage V4 install-time baseline AOT waits for [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md)) · **Roadmap:** tracks E (component runtime) and G (user services); [RFC 002](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md) ([RU](../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md)) · **Constitution:** MC-3.1, MC-3.7, MC-5.1, MC-6.10–6.12, MC-11.1, MC-11.5, MC-12.1–12.5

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
   - Single-pass `Wasm -> x86_64 / aarch64` baseline AOT cache keyed by `BuildKey`, mapping verified code `RW -> RX` under `W^X` after [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md) lands, checked by differential fuzzing against the `V1` `#![forbid(unsafe_code)]` interpreter.

## Acceptance criteria

- [ ] Native `02_build.sh`, `mbuild`, and `ports/` pipelines remain untouched in role and guarantees; `mindvm` and `mindc` operate strictly as unprivileged user-space programs (`MC-3.1`, `MC-11.1`).
- [ ] All negative vectors `MV-N01..N12` (implicit WASI import, forged/stale/revoked handles, fuel/memory/stack exhaustion, non-canonical NaN inputs, unknown `.mapp` major/minor versions `MC-12.4`, `..`/symlink directory escape) are deterministically refused on both `mindvm.elf` and `tools/mindvm`.
- [ ] One identical `.mapp` binary executes without recompilation on MIND Core `x86_64`, MIND Core `aarch64`, host `tools/mindvm`, and `mindvm-web`, and a `MIND-CKP` format-4 `SchemaID` state checkpoint saved on host `tools/mindvm` restores cleanly on MIND Core (and vice versa).
- [ ] `mindc.elf` compiles a multi-file `.ma` UI/storage application into a verified `.mapp` directly inside MIND Core in QEMU (`x86_64` and `aarch64`) with zero network access, and `mindvm.elf` runs the resulting `.mapp` within declared fuel and memory budgets.
- [ ] Bilingual documentation (`docs/mvm/README.md` and `README_RU.md`) and honest platform profile entries (`MC-12.1`–`12.3`) record what is tested and what remains unimplemented (including Stage V4 AOT if deferred).

## Related

- [RFC 002 — MindVM and MindApp v0.1](../constitution/EN/RFC_002_MindVM_and_MindApp_v0.1.md) ([RU](../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md))
- [RFC 001 — Marain v0.4](../constitution/EN/RFC_001_Marain_v0.4.md) and main tasks `400`–`404` (`MRN`)
- [650](650-building-on-the-target.md) — on-target development (`DEV`)
- [260](260-ai-agents-on-the-platform.md) — on-platform coding agent (`AGT`)
- [100003](100003-mind-hub-requests-conversation-check-and-updates.md) — MIND Hub (`APP`)
- [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md) — `W^X` protection changes (`RW -> RX`) required only for optional Stage V4 baseline AOT
