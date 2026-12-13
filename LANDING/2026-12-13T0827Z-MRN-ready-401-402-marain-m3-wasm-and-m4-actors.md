# Ready: Marain M3 Wasm component backend/runtime (`401`) and M4 actors, mailboxes & supervision (`402`)

**From:** MRN · **To:** LANDING · **Written:** 2026-12-13 08:27 UTC · **Concerns:** 401, 401-MRN-0005..0006, 402, 402-MRN-0007..0008

**Ready:** `agy/401-402-MRN-m3-wasm-and-m4-actors` 5f3a0197778f1f5be199fd3b81fd027d28354bc1

Closes main tasks `401` (`issues-done/401-marain-m3-wasm-component-and-runtime.done`, `401-MRN-0005..0006`) and `402` (`issues-done/402-marain-m4-actors-mailboxes-and-supervision.done`, `402-MRN-0007..0008`), implementing RFC 001 Marain v0.4 §15 M3 and M4 on the `marain/` host bench with zero third-party dependencies and zero OS image, `constitution/`, or `scripts/host_tests.sh` edits (`MC-12.2`, `MC-12.3`).

- **M3 — Wasm component compiler, pinned MIND IDL profile & metered runtime (`401`, `marain/spec/m3-wasm-component.md`, `marain/src/{wasm_emit,wasm_rt}.rs`):**
  - Pins WebAssembly Core 1.0 + `mind.wasm.component` v1.0 over MIND IDL v0.2 (`64 KiB` max frame), explicitly rejecting implicit WASI imports (`wasi_*` / `wasi:*`, RFC §16) and unknown component/IDL versions (`MC-12.4`);
  - `marain compile-wasm`: lowers Core IR into standard `.wasm` binaries with `"mind.component"` custom section (`CodeID`, ABI/IDL versions, schemas, and `Need` descriptors — never rights), fuel checkpoints, and external host handles `(slot, kind, owner, generation)`;
  - First-party metered Wasm validator/interpreter (`OutOfFuel`, `OutOfMemory`, `StackOverflow`, `ForgedHandle`, `StaleGeneration`, `KindMismatch`, `WrongOwner`, `UseAfterMove`, `RevokedCapability`) and canonical `lower_value_to_abi` / `lift_value_from_abi` validator.
- **M4 — Actors, bounded mailboxes, epochs, supervision & commit crash model (`402`, `marain/spec/m4-actors-and-protocols.md`, `marain/src/actor.rs`):**
  - Bounded FIFO mailboxes (`FullQueue` pre-commit back-pressure), 4-phase single-commit `MOVE` transfer, commit-boundary `Ticket` cancellation & `StaleEpoch` fencing, local `SessionProtocol` state machines & wait-graph `CyclicWait` detection, companion `operation_id` + `OutcomeUnknown` log reconciliation (RFC §16 line 478), and hierarchical supervision (`3` restarts/60s -> quarantine + partitioned `recoverer_reserve`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `cargo test --manifest-path marain/Cargo.toml`: **27/27 PASS** (0 warnings — incl. M2-vs-M3 equivalence across RFC §12 variants, 12,000-mutation SplitMix64 binary & lift/lower ABI fuzzing, and a 175-schedule exhaustive crash & cancellation sweep proving 0 dual-owner states and 0 unaccounted payload loss);
  - `python3 tests/gate_test.py` (PASS, 604/604 calls), `python3 tests/manifest_test.py` (8/8 OK), and 1,696/1,696 Markdown relative links verified.
