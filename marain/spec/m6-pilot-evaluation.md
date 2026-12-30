# Marain M6 Cognitive-Plane Pilot & Quantitative Evaluation vs `#![no_std]` Rust + MIND IDL

**Status:** M6 cognitive-plane pilot & continuation evaluation (`404-MRN-0011`, `404-MRN-0012`; main task `404`).
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) (`MC-2.1`, `MC-3.1`, `MC-6.10`–`6.12`, `MC-11.1`, `MC-11.2`, `MC-12.1`–`12.4`) and [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md) §§14–16.

---

## 1. Evidence & Non-Attestation Boundary (`MC-12.1`, `MC-12.2`, `MC-12.3`, RFC 001 §15)

1. **Tested configuration (`MC-12.1`):** All native MIND Core measurements in this report were collected by executing [`mrnpilot`](../../mrnpilot/src/main.rs) (`mrnpilot check` and `mrnpilot bench`) inside full MIND Core OS images (`usb_root/mrnpilot.elf` and `aarch64_root/mrnpilot.elf`) booted under QEMU (`qemu-system-x86_64` with OVMF, 4 vCPUs, calibrated 3.413 GHz TSC; and `qemu-system-aarch64` on `virt`, 4 vCPUs, 62.5 MHz ARM generic timer) via `python3 tests/qemu_smoke.py --suites mrnpilot`. No claim is transferred to untested physical boards until `mrnpilot bench` is run on those boards.
2. **Tests are not proofs (`MC-12.2`):** Passing the 33 host Cargo test suites (`marain/tests/*.rs`) and the live MIND Core QEMU `mrnpilot` suite demonstrates conformance to those test vectors, fault injections, and bounded state models only; it is not a mechanized soundness proof.
3. **Explicit absence of M7 (`MC-12.3`, RFC 001 §15 line 443):** Per RFC 001 §15 (*"the absence of M7 is not hidden behind a successful M6"*), **M7 extensions are not implemented and are not claimed**:
   - no `rt` real-time / kernel / driver dialect (kernel, drivers, and boot services remain `#![no_std]` Rust);
   - no zero-copy shared-memory `MOVE` projection across hardware page tables (M6 uses canonical copied lift/lower frames bounded to `<= 64 KiB`);
   - no remote cross-machine Marain actor transport;
   - no mechanized multi-party session-type composition proofs.

---

## 2. M6 Pilot Architecture on MIND Core (`mrnpilot/`)

The native MIND Core program [`mrnpilot/`](../../mrnpilot/) (`REQUEST_CONSOLE | REQUEST_BLOCKSTORE | REQUEST_OWN`, zero third-party crates, `#![forbid(unsafe_code)]` across 100% of runtime, pilot, and baseline logic in [`wasm_no_std.rs`](../../mrnpilot/src/wasm_no_std.rs), [`pilot.rs`](../../mrnpilot/src/pilot.rs), and [`rust_baseline.rs`](../../mrnpilot/src/rust_baseline.rs)) embeds and executes two real Marain components compiled deterministically by `marain compile-wasm` (enforced byte-for-byte in CI by [`marain/tests/m6_pilot_artifacts_sync.rs`](../../marain/tests/m6_pilot_artifacts_sync.rs)):

1. **Cognitive-plane orchestrator ([`mrnpilot/marain_src/orchestrator.mrn`](../../mrnpilot/marain_src/orchestrator.mrn) -> `orchestrator.wasm`, `2,830` bytes):**
   - `CodeID`: `mrn1:26bbc2caf8d4b8d4c2869126ad73eb686c10e922abc31e8e60ce5691140aa212`
   - `ArtifactCID` (SHA-256): `08f116796e7ac2ce3de1e2ae1a04292a8249f3ef97824dbee3378963aba79b47`
   - Pure integer and algebraic-data-type cognitive routing (`RouteKind::{LocalNnd, SummarizeFirst, RejectBudget}`) with **zero floating-point instructions** in Core (closing RFC 001 §16 line 479: neural weights and floating-point / quantized tensor math belong to `nnd` and NRL, while Marain orchestrates budgets, provenance digests, capability-attenuated audit receipts, and state transitions).
   - Commits portable `MRN-ST01` typed state (`111` bytes, `SchemaID`-headered, zero raw Wasm linear-memory dumps) + `MIND-CKP` format-4 manifests (`Needs`: `store` `Refuse`, `log` `Refuse`, `telemetry` `Degrade`) to MIND Core's live `SLOT_BLOCKSTORE` service via [`mind::checkpoint`](../../libmind/src/checkpoint.rs).
2. **Bounded supervisor & fault target ([`mrnpilot/marain_src/supervisor.mrn`](../../mrnpilot/marain_src/supervisor.mrn) -> `supervisor.wasm`, `2,239` bytes):**
   - `CodeID`: `mrn1:0979a650d3939f48e34914faec60ae3d3718b6aad0e87ee2ff0b3a5be2c389ce`
   - `ArtifactCID` (SHA-256): `bd7206405013f13a6dabd8ea7995f9dd4407685b355a5e54f6d55e939948d940`
   - Enforces the `3`-restarts-per-window -> `Quarantined` (`epoch == 0`) lifecycle policy with monotone epoch bumps (`1 -> 2 -> 3 -> 4 -> 0`), stale-epoch fencing, and isolated supervisor `recoverer_reserve` survival under live fault injections (`fault_infinite_loop` -> `OutOfFuel` / `StackOverflow`, `fault_exhaust_memory` -> `OutOfMemory`, `ForgedHandle`, `StaleGeneration`, `RevokedCapability`, and mid-effect crash `"outcome unknown"` keyed publication reconciliation via `mind::checkpoint::reconcile`).
3. **Idiomatic `#![no_std]` Rust + MIND IDL baseline ([`mrnpilot/src/rust_baseline.rs`](../../mrnpilot/src/rust_baseline.rs)):**
   - Implements the exact same cognitive routing (`classify_route`, `fast_route_pure`, `plan_cognitive_turn`), attenuated `RustLogCap` capability wrapper, `SLOT_BLOCKSTORE` checkpoint payload, and `RustBoundedSupervisor` directly in `#![no_std]` Rust over `libmind`, verified for 1-to-1 output, audit-log, revocation, and quarantine parity during `mrnpilot check`.

---

## 3. Quantitative Measurements on MIND Core (`x86_64` and `aarch64`)

### 3.1 Artifact Sizes, Memory Footprint & Source Volume

| Metric | Marain Wasm Component Path | `#![no_std]` Rust + MIND IDL Path | Notes |
|---|---|---|---|
| Scenario source LOC (non-blank, non-comment) | **141 LOC** (`orchestrator.mrn` + `supervisor.mrn`; 167 total lines) | **164 LOC** (`rust_baseline.rs`; 186 total lines) | Comparable expressiveness (~14% fewer lines in Marain) |
| Compiled component / binary unit size | **2,830 B** (`orchestrator.wasm`) + **2,239 B** (`supervisor.wasm`) = **5,069 B** | **242,040 B** (`x86_64`) / **243,824 B** (`aarch64`) per standalone ELF (`tally.elf` reference) | Additional Marain cognitive plugins ship as 2–3 KiB portable `.wasm` blocks rather than 240 KiB static-PIE ELFs |
| Full `mrnpilot.elf` static-PIE image | **437,584 B** (`x86_64`) / **440,648 B** (`aarch64`) | Included inside `mrnpilot.elf` | Embeds `libmind` + `wasm_no_std` (2,254 code LOC) + both `.wasm` modules + Rust baseline + check/bench suite |
| Guest Wasm linear memory quota | **65,536 B** (1 Wasm page; max capped per quota) | Shares host process address space (unless isolated as separate OS process) | Deterministic per-component memory ceiling inside one host process |
| `libmind` heap delta at Wasm instantiation | **163,840 B** (`40` x 4 KiB pages on both `x86_64` and `aarch64`) | `< 4,096 B` in-process (`>= 1` OS process image if process-isolated) | Includes initial `libmind` heap arena + decoded instruction/jump tables + 64 KiB Wasm page |
| Persistent state snapshot (`MRN-ST01`) | **111 B** (`SchemaID` + 4 x `u64` fields) | **111 B** (`MRN-ST01` / custom codec) | **590x smaller** than a 64 KiB linear-memory dump and portable across `x86_64` <-> `aarch64` |

### 3.2 Execution, Setup & Checkpoint Latency (`mrnpilot bench`)

Note on cycle counters: on `x86_64`, `mind::time::rdtsc()` reads the 3.413 GHz processor timestamp counter (`clock_res_ns = 1`); on `aarch64` (`QEMU virt`), `rdtsc()` reads `CNTVCT_EL0` at the 62.5 MHz ARM generic timer frequency (`16 ns` per tick).

| Operation (`mrnpilot bench`) | Architecture | Marain Wasm Component | `#![no_std]` Rust Baseline | Relative Cost & Context |
|---|---|---|---|---|
| **Cold setup** (SHA-256 `ArtifactCID` verify + Wasm decode + WASI/ABI check + 64 KiB page init, `N = 50`) | `x86_64` | **345,076 ns** (`345.1 µs`, `1,176,895` TSC cy) | **751 ns** (`0.75 µs`, `2,858` TSC cy) | Paid once at actor startup / update, amortized across turns |
| **Cold setup** (`N = 50`) | `aarch64` | **729,904 ns** (`729.9 µs`, `45,688` timer ticks) | **1,600 ns** (`1.60 µs`, `93` timer ticks) | Paid once at actor startup (`< 0.75 ms`) |
| **Warm pure cognitive turn** (`fast_route_pure`, `244` fuel steps, `N = 500`) | `x86_64` | **17,138 ns** (`17.1 µs`, `58,602` TSC cy) | **105 ns** (`0.11 µs`, `386` TSC cy) | ~163x slower than native `rustc -O`, yet **58,000 turns/sec** on one core |
| **Warm pure cognitive turn** (`244` fuel steps, `N = 500`) | `aarch64` | **24,040 ns** (`24.0 µs`, `1,505` timer ticks) | **110 ns** (`0.11 µs`, `7` timer ticks) | **41,500 turns/sec** in pure `#![forbid(unsafe_code)]` interpreter |
| **Warm audited turn** (`plan_cognitive_turn` + `Log.write` cap check & string lift/lower, `498` fuel steps, `N = 500`) | `x86_64` | **35,989 ns** (`36.0 µs`, `123,046` TSC cy) | **7,685 ns** (`7.69 µs`, `2,996` TSC cy) | **~4.7x** ns ratio once string formatting & capability policy checks are included (`36 µs` total) |
| **Warm audited turn** (`498` fuel steps, `N = 500`) | `aarch64` | **67,245 ns** (`67.2 µs`, `4,206` timer ticks) | **1,104 ns** (`1.10 µs`, `70` timer ticks) | `67.2 µs` per audited orchestration turn |
| **Live `SLOT_BLOCKSTORE` checkpoint round-trip** (`put` state + `put` `MIND-CKP` v4 + atomic 2-name CAS `commit` + `restore`, `N = 20`) | `x86_64` | **3,817,881 ns** (`3.82 ms`) | **3,817,881 ns** (`3.82 ms`, identical wire protocol) | Audited Wasm turn (`36 µs`) is **0.94%** of one `SLOT_BLOCKSTORE` checkpoint commit |
| **Live `SLOT_BLOCKSTORE` checkpoint round-trip** (`N = 20`) | `aarch64` | **9,364,240 ns** (`9.36 ms`) | **9,364,240 ns** (`9.36 ms`, identical wire protocol) | Audited Wasm turn (`67 µs`) is **0.72%** of one `SLOT_BLOCKSTORE` checkpoint commit |

---

## 4. TCB, Fault-Containment & Ergonomics Comparison (RFC 001 §§14–16)

| Dimension | Marain Wasm Component (`mrnpilot` + `marain`) | Idiomatic `#![no_std]` Rust + MIND IDL (`libmind`) |
|---|---|---|
| **Runtime TCB on MIND Core** | `mrnpilot/src/wasm_no_std.rs` (**2,254 code LOC**, 100% `#![forbid(unsafe_code)]`) + `libmind` + kernel | `rustc` / LLVM (~2M+ LOC offline compiler) -> native machine code isolated by MIND Core kernel page tables + `libmind` |
| **Offline compiler TCB** | `marain/src/*.rs` (~23.8k LOC zero-dep Rust); **untrusted at load time** because `wasm_no_std` re-validates structure, WASI prohibition, bounds, and handle types on MIND Core | `rustc` + LLVM + `scripts/mind_idl.py` (trusted to emit valid PIE machine code unless sandboxed separately) |
| **Effect & ambient-authority visibility** | In the function signature (`fn plan(...) -> {Log} ...`) and `"mind.component"` `required_needs`; implicit WASI rejected at load time | Enforced at process boundary by `mind::request!(...)` and `SLOT_*` capability table; internal helper functions within a crate can call any granted `SLOT_*` unless wrapped manually |
| **In-process CPU / memory / recursion containment** | **Deterministic per-turn quotas** (`OutOfFuel` at exact instruction count, `OutOfMemory` at 1 Wasm page, `StackOverflow` at exact frame depth) without killing the host supervisor or touching `recoverer_reserve` | Native infinite loop or stack overflow faults/preempts the entire OS task; isolating untrusted plugins requires spawning a separate MIND Core process per plugin |
| **Development & debugging ergonomics** | Small, uniform surface language with `CodeID` invariant to comments/renaming and explicit `SchemaID` migration; lacks Rust's mature IDE ecosystem, DWARF debuggers, and crate ecosystem | Full Rust tooling, `cargo clippy`, DWARF stack traces, zero-overhead native execution, direct access to all `libmind` modules |

---

## 5. Closing RFC 001 §16 Open Questions for M5 & M6

1. **Checkpoint portability (§16 row 5):** Closed in M5/M6 by prohibiting raw Wasm linear-memory snapshots and persisting `MRN-ST01` values headered by `SchemaID = mrn1:<sha256(canonical_type_ast)>` (`111` bytes in `mrnpilot`), portable across `x86_64` and `aarch64`.
2. **Checkpoint protocol (§16 row 7):** Closed by adopting MIND Core's exact `MIND-CKP` format-4 two-name compare-and-swap protocol (`checkpoint/<name>` and `checkpoint/<name>/state`) and `Key::Publication` reconciliation (`mind::checkpoint::reconcile`), verified live against `SLOT_BLOCKSTORE` on both architectures.
3. **Role of the language in the cognitive plane (§16 row 8):** Confirmed by measurement. Keeping floating-point and tensor math **out** of Marain Core (delegating inference to `nnd`/NRL and HTTPS transport to `ask`/`tls`/`parse`) keeps the on-OS Wasm validator/interpreter TCB at **2,254 safe Rust LOC** while `36–67 µs` per audited turn adds `< 1%` overhead relative to `SLOT_BLOCKSTORE` checkpointing (`3.8–9.4 ms`) and `< 0.1%` relative to model inference (`50–1,000+ ms`).
4. **Cost of a new language (§16 row 6):** Maintaining `marain/` (~23.8k LOC host compiler/checker/models) + `wasm_no_std.rs` (2,254 LOC on-OS runtime) is justified **only** where hot-loadable, content-addressed (`2–3 KiB` `.wasm`), deterministically fuel/memory-metered cognitive plans, policies, and workflow orchestrators are needed; it is **not** justified as a replacement for `#![no_std]` Rust in throughput-critical services, drivers, or media/crypto pipelines (`160x` raw compute overhead in an interpreter).

---

## 6. M6 -> M7 Continuation Decision

**Recommendation: Narrow, targeted continuation in the cognitive/workflow plane; do NOT expand Marain into kernel, drivers, or general OS services.**

1. **Keep `#![no_std]` Rust + MIND IDL as the sole systems language of MIND Core** for the kernel, drivers, storage, networking, cryptography, UI, and `nnd`/NRL compute kernels.
2. **Retain Marain M0–M6 (`marain/` + `mind.wasm.component` v1.0) as the sandboxed policy & workflow orchestration format** for compact (`2–3 KiB`), content-addressed (`CodeID`), fuel-metered agent plans and supervised workflows checkpointed via `MIND-CKP` format 4.
3. **Defer M7 indefinitely until concrete workload pressure exists:**
   - **Do not build `rt` (real-time/driver dialect):** `#![no_std]` Rust already serves MIND Core's TCB and drivers directly without duplicating `rustc`.
   - **Do not add zero-copy shared-memory `MOVE` or remote actors yet:** `<= 64 KiB` copied lift/lower takes microseconds in cognitive orchestration, whereas shared-memory revocation and distributed actor consensus carry substantial kernel/protocol complexity that belongs in dedicated `KRN`/`NET` tracks first.
   - Before any production claim on physical machines (`MC-12.1`), run `mrnpilot check` and `mrnpilot bench` on the maintainer's physical `x86_64` and `aarch64` boards alongside `agent` / `nnd` integration.
