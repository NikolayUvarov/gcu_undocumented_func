# Marain M0 Contradictory and Negative Examples

Per RFC 001 §15 M0 and §15.1, every core invariant of Marain is paired with a concrete negative or contradictory example demonstrating what the language or runtime refuses and why. Each entry below maps **1-to-1** to a standalone file under `marain/examples/negative/` and an automated assertion in `marain/tests/negative_catalog.rs`.

## 1. Static front-end and checker refusals (M1)

| ID | File in `marain/examples/negative/` | Violated rule & RFC / Constitution citation | Expected refusal |
|---|---|---|---|
| `N01` | `n01_undeclared_effect.mrn` | Function performs `Net.fetch(...)` while declaring only `-> {Log} Result<Unit, NetError>` (`RFC 001 §3.2, §15.1`, `MC-11.2`) | `TypeError::UndeclaredEffect` naming `Net` |
| `N02` | `n02_effect_hidden_in_var.mrn` | Polymorphic function `fn sneak<effect e>() -> {e} ...` performs concrete `Log.write` without `{Log \| e}` (`RFC 001 §3.2`) | `TypeError::UndeclaredEffect` naming `Log` |
| `N03` | `n03_use_after_move.mrn` | `iso<Bytes>` moved via `move buf`, then read or moved a second time (`RFC 001 §5, §12, §15.1`, `MC-2.5`) | `TypeError::UseAfterMove` pointing to move span and reuse span |
| `N04` | `n04_missing_move_annotation.mrn` | Named `iso<Bytes>` or `Cap<Log>` variable passed by value without explicit `move` (`RFC 001 §5, §7.3`) | `TypeError::MissingMoveAnnotation` |
| `N05` | `n05_inconsistent_branch_move.mrn` | Outer `iso<Bytes>` consumed in `if` true branch and left unconsumed in `else` branch (`RFC 001 §5`, `400-MRN-0003`) | `TypeError::InconsistentBranchConsumption` |
| `N06` | `n06_cap_hidden_in_val.mrn` | Packaging `Cap<Log>` (or a record containing `Cap<Log>`) inside `val<...>` to implicitly duplicate authority (`RFC 001 §5, §15.1`, `MC-3.1`) | `TypeError::HiddenAuthorityInVal` |
| `N07` | `n07_escaping_borrow.mrn` | Returning `ref<Bytes>` (`borrow(x)`) from a block/function or storing `ref<T>` in a record (`RFC 001 §5, §15.1`) | `TypeError::EscapingBorrow` |
| `N08` | `n08_borrow_across_perform.mrn` | Holding a live lexical borrow `let r: ref<Bytes> = borrow(buf)` across `perform Log.write(...)` or moving `buf` while `r` is live (`RFC 001 §5`) | `TypeError::BorrowAcrossSuspension` |
| `N09` | `n09_double_resume.mrn` | Single-shot handler clause calls `resume(...)` twice sequentially (`RFC 001 §4.2, §15 M2, §15.1`) | `TypeError::DoubleResume` |
| `N10` | `n10_share_rw_forbidden.mrn` | Function or record uses `MemoryObject<SHARE_RW>` in Core MVP (`RFC 001 §5`, `MC-2.6`) | `TypeError::ShareRwProhibited` |
| `N11` | `n11_unconsumed_linear_endpoint.mrn` | Active non-terminal `Endpoint<AuditStream, Open>` goes out of scope (or is passed to `drop`) without transitioning to `Closed` (`RFC 001 §5, §7.4`) | `TypeError::UnconsumedLinear` / `TypeError::CannotDropLinear` |
| `N12` | `n12_forged_cap_from_u64.mrn` | Attempting to construct or cast `Cap<Net>` from a `U64`, `Bytes`, or variant constructor (`RFC 001 §5`, `MC-3.1`) | `TypeError::TypeMismatch` / `ResolveError` (no `Cap` constructor exists) |
| `N13` | `n13_ipc_cap_forbidden_by_contract.mrn` | Sending a payload containing `Cap<Log>` over a `contract` with `allow_caps: false` or wrong message type (`RFC 001 §7.2, §7.4`) | `TypeError::CapForbiddenByContract` |
| `N14` | `n14_non_exhaustive_match.mrn` | `match` over `Result` or user `enum` omits `Err` / variant without catch-all (`RFC 001 §3.1`) | `TypeError::NonExhaustiveMatch` |

## 2. Contradictory design claims explicitly rejected by M0–M2

RFC 001 §17 lists erroneous theses from early discussions that a valid implementation MUST NOT claim or allow:

1. **Contradiction C1 ("Manifest grants capabilities"):**
   - *False claim:* Listing `requires_effects: [Log, Net]` in a manifest entitles the actor to perform network operations.
   - *Actual M2 behavior:* `Manifest` produces `ManifestNeeds` only. Launching without an explicit `Supervisor` binding refuses launch (`LaunchError::MissingEffectBinding`); binding a handler without a live `CapHandle` refuses execution (`EvalError::CapabilityDenied`); unknown authority keys in a manifest fail parsing (`ManifestError::UnknownOrForbiddenField`).
2. **Contradiction C2 ("Compiler checks alone guarantee single-use of moved values or single-shot continuations"):**
   - *False claim:* Once static checking exists, the runtime need not track ownership or continuation state.
   - *Actual M2 behavior (`RFC 001 §15.1` — "the runtime does not trust the compiler alone"):* Bypassing the M1 checker and feeding unchecked Core IR with a double `resume` or a post-`MOVE` `iso` read directly into the M2 evaluator traps dynamically with `EvalError::DoubleResume` and `EvalError::UseAfterMove`.
3. **Contradiction C3 ("Timeout during IPC/external operation returns exclusive ownership to sender"):**
   - *False claim:* If a peer does not reply within a deadline, the caller automatically regains exclusive ownership of the sent `iso` / device resource.
   - *Actual M2 behavior (`RFC 001 §7.5`):* Only pre-commit `try_send -> Rejected` or `ReconcileEvidence::ConfirmedNotAccepted` / `FencedAtResource` returns exclusive ownership; `ReconcileEvidence::TimeoutOnly` keeps `OpOutcome::OutcomeUnknown` and holds the resource accounted in escrow.
4. **Contradiction C4 ("Passing M0–M2 host tests attests MIND Core OS isolation or zero-copy DMA safety"):**
   - *False claim:* A green `cargo test` in `marain/` proves that `MOVE` or capability revocation holds on x86-64 or aarch64 hardware.
   - *Actual boundary (`MC-12.1`, `MC-12.2`, `MC-12.3`, `RFC 001 §15`):* Host bench simulation tests M0–M2 language and reference-evaluator rules only; kernel/hardware guarantees belong exclusively to the platform profiles in `docs/profile/`.
