# Marain M0–M6 Specification & Pilot Evaluation (Draft 0.4)

**Status:** M0–M6 specification, host-bench verification, and MIND Core cognitive-plane pilot evaluation (`400-MRN-0001`..`0004`, `401-MRN-0005`..`0006`, `402-MRN-0007`..`0008`, `403-MRN-0009`..`0010`, `404-MRN-0011`..`0012`; main tasks `400`, `401`, `402`, `403`, `404`).
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) and [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md).

## 1. Scope and non-attestation boundary (`MC-12.1`, `MC-12.2`, `MC-12.3`, RFC 001 §15)

This directory specifies the deterministic **Marain Core** language, component/actor execution model, persistent state/AOT model, and cognitive-plane pilot implemented across stages **M0** (specification), **M1** (lexer, parser, name resolution, static type/effect/ownership checker, canonical binary codec, and `CodeID`), **M2** (reference evaluator, single-shot handlers, affine/linear resources, manifest non-authority, and simulated local IPC), **M3** (WebAssembly 1.0 + `mind.wasm.component` v1.0 backend, canonical lift/lower validator, and metered runtime), **M4** (actors, bounded FIFO mailboxes, lifecycle epochs, tickets/cancellation, supervision, and commit crash model), **M5** (`SchemaID` portable typed checkpoints, `MIND-CKP` format-4 two-name CAS commits, `Need` rebinding, verified schema migration, reproducible `BuildKey` AOT cache, and replay log), and **M6** (`mrnpilot` native `#![no_std]` cognitive-plane orchestrator and bounded supervisor pilot on MIND Core `x86_64` and `aarch64`, measured side-by-side against `#![no_std]` Rust + MIND IDL).

**Explicit trust and evidence boundary:**

1. The Constitution prevails over RFC 001 and over this specification in every case of conflict. Any change to RFC 001 itself requires a maintainer amendment in both English and Russian (`MC-12.5`).
2. Passing M0–M5 host-bench checks or M6 QEMU `x86_64`/`aarch64` pilot runs **does not attest physical hardware latency, driver/DMA isolation, hardware power-fail flush durability, or zero-copy `MOVE` guarantees** (`MC-12.1`, `MC-12.2`, `MC-12.3`, RFC 001 §2 and §15). Evidence applies strictly to the stated configuration (`marain/` host bench and QEMU `x86_64`/`aarch64` for `mrnpilot`).
3. **Absence of M7 is explicit (RFC 001 §15 line 443):** **M7** extensions (`rt` real-time dialect, zero-copy shared-memory `MOVE` projection, remote cross-node actors, and mechanized session-type composition proofs) are **not** implemented or claimed here.
4. On MIND Core, authority, isolation, revocation, and resource budgets are enforced by the kernel and trusted system services regardless of the source language of a component (`MC-2.1`, `MC-3.1`, `MC-11.1`, `MC-11.2`). A compiled or checked Marain module is untrusted input until verified and bound by an authorized launcher.
5. Test runs, fault sweeps, and fuzzing demonstrate conformance to the stated test vectors and bounded state models only; tests are not proofs (`MC-12.2`).

## 2. Allocation of responsibilities

Following RFC 001 §2, properties are divided across distinct layers so that language checks are never confused with runtime or OS enforcement:

| Layer | Enforces in M0–M6 | Outside its authority |
|---|---|---|
| M1 Front end (`lexer`, `parser`, `resolve`) | Unambiguous grammar, lexical scoping, De Bruijn binder normalization, explicit dependency `CodeID` pinning | Dynamic capability validity, runtime resource budgets |
| M1 Static checker (`check`) | Type soundness for Core, effect-row coverage, affine `MOVE` consumption, branch consumption agreement, lexical `ref<T>` non-escape, single-shot `resume`, absence of `Cap` inside `val<T>`, local IPC contract state transitions | Untrusted peer behavior, revocation after launch, termination of general recursion |
| M1 Canonical codec (`codec`) | Versioned canonical binary Core IR (`marain.core`), `mrn1:<sha256>` `CodeID` invariant to comments/whitespace/alpha-renaming and sensitive to semantics and dependency `CodeID`s | Semantic equivalence of structurally distinct algorithms, target ABI compatibility |
| M2 Reference evaluator & bench supervisor (`eval`, `ipc`, `manifest`) | Runtime generation/consumed tags on affine resources and single-shot continuations, handle table validation (type, owner, generation, revocation, ABA exclusion), fuel/depth quotas, manifest non-authority (`Need` vs `LaunchGrant`), atomic local `try_send` (`Accepted` vs `Rejected`) | Hardware memory protection, physical DMA fences, microarchitectural side channels (`MC-10.5`), distributed consensus |
| M3 Wasm compiler & metered runtime (`wasm_emit`, `wasm_rt`) | Standard `\0asm` v1 binary emission + `"mind.component"` v1.0 contract, implicit WASI rejection, pre-allocation lift/lower bounds (UTF-8, length, depth), instruction fuel / page / call-depth quotas, host handle table outside guest memory | Native CPU ISA sandboxing, OS kernel syscall filtering |
| M4 Actor & supervision engine (`actor`) | `(actor_id, epoch)` fencing, bounded FIFO mailboxes, single-commit-point `MOVE` conservation (`owners <= 1`, `0` unaccounted loss), ticket cancellation at commit boundary, session state & wait-graph cycle checks, `3`-restart quarantine, isolated `recoverer_reserve` | Hardware timer interrupts, cross-machine distributed consensus |
| M5 Persistent state & reproducible AOT cache (`state`, `aot_cache`) | `SchemaID`-typed `MRN-ST01` snapshots (no raw linear-memory dumps), `MIND-CKP` format-4 two-name CAS commits, `Need` rebind & revocation preservation (`MC-6.11`), keyed `Pending` effect reconciliation (`MC-6.10`), verified `SchemaMigrator` / `IncompatibleSchema` refusal, `BuildKey` + `ArtifactCID` verification, `ReplayLog` gap refusal | Physical NVMe/AHCI/SD controller flush semantics |
| M6 Native MIND Core cognitive-plane pilot (`mrnpilot/`) | `#![no_std]` + `#![forbid(unsafe_code)]` Wasm component loader/validator/interpreter on MIND Core (`x86_64`, `aarch64`), live `SLOT_BLOCKSTORE` format-4 checkpointing/fencing/reconcile, bounded supervisor fault containment, and quantitative comparison vs `#![no_std]` Rust + MIND IDL | Real-hardware board benchmarks (`MC-12.1`), M7 extensions (`rt`, zero-copy, remote actors, mechanized proofs) |

## 3. Specification documents

- [`grammar.md`](grammar.md) — Lexical structure, unambiguous EBNF surface grammar, block sequencing rules, and alpha-normalized Core IR normal form.
- [`types-effects-ownership.md`](types-effects-ownership.md) — Types, algebraic effect rows and polymorphism, ownership kinds (`Val`, `Affine`, `Linear`), `iso<T>`, `val<T>`, `ref<T>`, `Cap<I>`, `MemoryObject<Mode>`, `Endpoint<P, S>`, branch agreement, and `Result` vs `Trap`.
- [`handlers-and-ipc.md`](handlers-and-ipc.md) — Three-level separation (effect, handler, capability), deep single-shot handlers, launch binding plans, manifest non-authority, local bounded IPC contracts, and `OpOutcome` / `reconcile`.
- [`code-id.md`](code-id.md) — Versioned canonical binary Core IR format, De Bruijn binder encoding, `rec` mutual recursion groups, `mrn1:<hex>` SHA-256 `CodeID`, round-trip rules, and explicit version refusal (`MC-12.4`).
- [`negative-examples.md`](negative-examples.md) — Contradictory and negative programs mapped 1-to-1 to `marain/examples/negative/*.mrn` and `marain/tests/negative_catalog.rs`.
- [`evaluation-vs-no-new-language.md`](evaluation-vs-no-new-language.md) — Architectural evaluation comparing Marain Core against restricted `#![no_std]` Rust + MIND IDL/WIT + generated capability wrappers (RFC 001 §14 and §15 M0).
- [`m3-wasm-component.md`](m3-wasm-component.md) — Pinned WebAssembly 1.0 + `mind.wasm.component` v1.0 / MIND IDL v0.2 profile, WASI prohibition, unforgeable handle descriptors, canonical lift/lower validator, and fuel/memory/stack quotas.
- [`m4-actors-and-protocols.md`](m4-actors-and-protocols.md) — Actor epochs, bounded FIFO mailboxes, single-commit `MOVE` crash model, tickets & cancellation, audited logging `operation_id` + `OutcomeUnknown`, session state & cyclic-wait checks, and supervisor `recoverer_reserve`.
- [`m5-state-and-aot-cache.md`](m5-state-and-aot-cache.md) — `SchemaID`-headered `MRN-ST01` portable state snapshots, `MIND-CKP` format-4 two-name atomic commits, `Need` rebind & revocation preservation, keyed `Pending` effect reconciliation, verified schema migration, `BuildKey` AOT cache, and `ReplayLog`.
- [`m6-pilot-evaluation.md`](m6-pilot-evaluation.md) — M6 cognitive-plane pilot on MIND Core (`mrnpilot` on QEMU `x86_64` and `aarch64`), quantitative measurements against `#![no_std]` Rust + MIND IDL, TCB comparison, and M6 -> M7 continuation analysis.

## 4. RFC 001 §15 M0–M6 traceability matrix

| RFC 001 §15 / §15.1 condition | Specification section | Executable artifact / automated test |
|---|---|---|
| M0: Core grammar, type/effect/ownership rules, errors, handlers, local IPC | [`grammar.md`](grammar.md), [`types-effects-ownership.md`](types-effects-ownership.md), [`handlers-and-ipc.md`](handlers-and-ipc.md) | `marain/tests/m1_parser_and_codeid.rs`, `marain/tests/m2_evaluator_and_sec12.rs` |
| M0: Contradictory and negative examples recorded | [`negative-examples.md`](negative-examples.md) | `marain/examples/negative/*.mrn`, `marain/tests/negative_catalog.rs` |
| M0: Clear trust boundary (host simulation attests no OS guarantee) | [`README.md`](README.md) §1–§2 | CLI output check in `marain/tests/m2_evaluator_and_sec12.rs` |
| M0: Comparison with the option without a new language | [`evaluation-vs-no-new-language.md`](evaluation-vs-no-new-language.md) | Documented trade-offs and M6 pilot criteria |
| M1: `CodeID` stable under whitespace, comments, local and import-alias renaming | [`code-id.md`](code-id.md) §3–§4 | `code_id_invariant_under_whitespace_comments_and_alpha_renaming` |
| M1: `CodeID` changes on literal, operator, type, effect, handler, or dependency `CodeID` change | [`code-id.md`](code-id.md) §4 | `code_id_changes_on_semantic_or_dependency_edits` |
| M1: Canonical round-trip (`encode -> decode -> pretty -> parse -> encode`) preserves definitions and `CodeID` | [`code-id.md`](code-id.md) §5 | `canonical_codec_pretty_parse_roundtrip_preserves_bytes_and_code_id` |
| M1: `rec` mutual recursion groups hashed consistently | [`code-id.md`](code-id.md) §3.4 | `mutual_recursion_rec_group_code_id_and_eval` |
| M2: Full example of RFC 001 §12 and its 7 verifiable variants | [`handlers-and-ipc.md`](handlers-and-ipc.md) §2–§3 | `marain/examples/rfc001_sec12.mrn`, `rfc001_section12_full_example_and_all_seven_variants` |
| M2: Double `resume` prohibited statically and dynamically | [`handlers-and-ipc.md`](handlers-and-ipc.md) §2.2 | `n09_double_resume.mrn` + `runtime_defense_in_depth_traps_on_bypassed_double_resume_and_use_after_move` |
| M2: Use-after-`MOVE` prohibited statically and dynamically | [`types-effects-ownership.md`](types-effects-ownership.md) §4 | `n03_use_after_move.mrn` + `runtime_defense_in_depth_traps_on_bypassed_double_resume_and_use_after_move` |
| M2: Rights never arise from the manifest (`MC-3.1`) | [`handlers-and-ipc.md`](handlers-and-ipc.md) §3.2 | `manifest_requests_needs_only_and_never_creates_rights` |
| §15.1: Hidden `Cap` inside `val<T>`, escaping `ref<T>`, `SHARE_RW` rejected | [`types-effects-ownership.md`](types-effects-ownership.md) §3 | `n06_cap_hidden_in_val.mrn`, `n07_escaping_borrow.mrn`, `n10_share_rw_forbidden.mrn` |
| §15.1: Local IPC `try_send` (`Accepted` vs `Rejected`) and `reconcile` timeout rule | [`handlers-and-ipc.md`](handlers-and-ipc.md) §4–§5 | `marain/examples/ipc_audit_pipeline.mrn`, `ipc_contract_move_queue_full_and_reconcile` |
| M3: Differential equivalence between M2 evaluator and M3 Wasm runtime | [`m3-wasm-component.md`](m3-wasm-component.md) §1–§4 | `differential_equivalence_m2_vs_m3_wasm_across_core_and_rfc_sec12` |
| M3 / §16: Pinned component ABI version, implicit WASI and unknown imports rejected | [`m3-wasm-component.md`](m3-wasm-component.md) §1–§2 | `wasm_validator_rejects_wasi_unknown_imports_and_bad_abi_versions` |
| M3 / §15.1: Corrupted/forged/revoked handles & fuel/memory/stack exhaustion | [`m3-wasm-component.md`](m3-wasm-component.md) §3–§4 | `wasm_handle_security_and_resource_quota_exhaustion` |
| M3 / §15.1: Fuzzing of Wasm binary decoder and canonical lift/lower validators (10,000+ inputs) | [`m3-wasm-component.md`](m3-wasm-component.md) §3.2–§3.3 | `fuzz_wasm_decoder_and_abi_lift_lower_10000_mutations` |
| M4: Crash model before/at/after commit & cancel (`<= 1` owner, `0` unaccounted loss) | [`m4-actors-and-protocols.md`](m4-actors-and-protocols.md) §2–§3 | `exhaustive_state_space_move_commit_and_cancel_crash_model_conserves_ownership` |
| M4 / §15.1: Mailbox overflow, stale epoch fencing, `3`-restart quarantine, supervisor cascade, recoverer reserve | [`m4-actors-and-protocols.md`](m4-actors-and-protocols.md) §1, §5 | `supervision_restart_budget_quarantine_failure_cascade_and_recoverer_reserve` |
| M4 / §15.1 / §16: Session sequence & cyclic-wait checks; `operation_id` + `OutcomeUnknown` log protocol | [`m4-actors-and-protocols.md`](m4-actors-and-protocols.md) §3.2, §4 | `session_protocol_sequence_validation_and_cyclic_wait_detection`, `rfc001_sec12_and_sec16_operation_id_deduplication_and_outcome_unknown_reconciliation` |
| M5 / §15.1 / §16: Power-loss sweep, `MIND-CKP` format-4 CAS fencing, revocation across restore, pending-effect reconcile | [`m5-state-and-aot-cache.md`](m5-state-and-aot-cache.md) §1–§4 | `power_loss_fault_sweep_fencing_retention_gc_and_pending_effect_reconciliation` |
| M5 / §15.1: Verified `SchemaID` v1 -> v2 migration, incompatible schema refusal, incomplete dependency refusal | [`m5-state-and-aot-cache.md`](m5-state-and-aot-cache.md) §5–§6 | `verified_schema_id_v1_to_v2_migration_incompatible_refusal_and_incomplete_dependency` |
| M5 / §15.1: `BuildKey` target/runtime/dependency sensitivity, AOT tamper detection, `ReplayLog` gap refusal | [`m5-state-and-aot-cache.md`](m5-state-and-aot-cache.md) §6–§7 | `build_key_target_runtime_dependency_sensitivity_and_aot_tamper_refusal`, `nondeterminism_replay_log_prevents_repeated_physical_actions_and_refuses_gaps` |
| M6: Native cognitive-plane orchestrator & bounded supervisor on MIND Core (`x86_64`, `aarch64`) + `SLOT_BLOCKSTORE` checkpointing | [`m6-pilot-evaluation.md`](m6-pilot-evaluation.md) §1–§3 | `mrnpilot/` (`mrnpilot check`), `marain/tests/m6_pilot_artifacts_sync.rs`, QEMU `--suites mrnpilot` |
| M6 / §15 / §16: Side-by-side measurements vs `#![no_std]` Rust + MIND IDL & M6 -> M7 continuation decision (M7 explicitly absent) | [`m6-pilot-evaluation.md`](m6-pilot-evaluation.md) §4–§6 | `mrnpilot bench` (`x86_64` and `aarch64`), `mrnpilot/src/rust_baseline.rs` |
