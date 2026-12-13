# Ready: Marain M5 persistent state & AOT recipe cache (`403`) and M6 native cognitive-plane pilot on MIND Core (`404`)

**From:** MRN · **To:** LANDING · **Written:** 2026-12-13 10:28 UTC · **Concerns:** 403, 403-MRN-0009..0010, 404, 404-MRN-0011..0012

**Ready:** `agy/403-404-MRN-m5-state-and-m6-pilot` e7af8baffb939b18188a4f79d7905aaeaf94f164

Closes main tasks `403` (`issues-done/403-marain-m5-state-checkpoint-and-aot-cache.done`, `403-MRN-0009..0010`) and `404` (`issues-done/404-marain-m6-cognitive-plane-pilot-and-evaluation.done`, `404-MRN-0011..0012`), stacked linearly on `agy/401-402-MRN-m3-wasm-and-m4-actors` (`5f3a0197778f`) + `origin/main` (`2a94b4bf0`), with zero third-party dependencies and zero `constitution/`, `libmind/src/lib.rs`, or `THIRD_PARTY.md` edits.

- **M5 — Portable typed checkpoints, schema migration & reproducible AOT cache (`403`, `marain/spec/m5-state-and-aot-cache.md`, `marain/src/{state,aot_cache}.rs`):**
  - `SchemaID = mrn1:<sha256(canonical_type_ast)>` and `MRN-ST01` portable typed value codec (rejecting raw Wasm memory dumps and authority handles, RFC 001 §16), exact `MIND-CKP` format-4 manifest codec & atomic two-name `Head` CAS commits, `Need` rebind preserving capability revocations (`MC-6.11`), keyed `Outcome::Pending` reconciliation (`MC-6.10`), verified `MigrationRegistry` (`IncompatibleSchema` refusal), `ReplayLog`, and `BuildKey` AOT cache (`marain build-aot` / `verify-aot`) refusing 1-byte tampering and incomplete dependencies.
- **M6 — Native `#![no_std]` cognitive-plane pilot on MIND Core & Rust baseline evaluation (`404`, `mrnpilot/`, `marain/spec/m6-pilot-evaluation.md`):**
  - `#![no_std]` `#![forbid(unsafe_code)]` `mrnpilot.elf` (`REQUEST_CONSOLE | REQUEST_BLOCKSTORE | REQUEST_OWN`, `wm`-menu clean) executing compiled `orchestrator.wasm` (`2,830` B) and `supervisor.wasm` (`2,239` B) inside MIND Core over live `SLOT_BLOCKSTORE` format-4 checkpoints, fault injection (`OutOfFuel`, `StackOverflow`, `OutOfMemory`, `ForgedHandle`, `StaleGeneration`, `RevokedCapability`, 3-restart quarantine + `recoverer_reserve`), and 1-to-1 parity + latency/memory/TCB benchmarks (`mrnpilot bench`) against `#![no_std]` Rust (`rust_baseline.rs`, warm audited turn `36.0 us` on `x86_64` / `67.2 us` on `aarch64`, `< 1%` of one `SLOT_BLOCKSTORE` checkpoint commit; explicit non-claim of M7 extensions per `MC-12.3` & RFC 001 §15).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `cargo test --manifest-path marain/Cargo.toml`: **33/33 PASS** (0 warnings);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites mrnpilot`) and QEMU `aarch64` (`--arch aarch64 --suites mrnpilot`): **ALL PASS** on both architectures;
  - `manifest_test.py` (8/8 OK), `gate_test.py` (604/604 + 35/35 PASS), and 1,852/1,852 Markdown relative links verified.
