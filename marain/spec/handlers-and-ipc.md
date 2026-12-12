# Marain M0 Effect Handlers, Authorization, and Local IPC

This document specifies the operational and static rules for algebraic effect handlers, supervisor launch binding, manifest non-authority, and local bounded IPC channels (`400-MRN-0001`, `400-MRN-0003`, `400-MRN-0004`, RFC 001 §4, §7, §11–§13).

## 1. Three distinct entities: effect, handler, capability (`RFC 001 §4.1`, `MC-3.1`)

Marain enforces a strict three-level separation:

1. **`effect E { fn op(x: A) -> B }` (Declaration):** Names a class of external or contextual operations and their value signatures. Declaring or importing `effect Net` creates zero authority.
2. **`handler H(...) for E { op(x, resume) => ... }` (Interpretation):** Defines how operations of `E` are answered over a delimited dynamic scope. A handler may be completely pure (such as `DenyNet` in RFC 001 §12, which immediately resumes with `Err(NetError.Denied)`), may run against an in-memory test double, or may forward constrained requests through a `Cap<E>` that it explicitly received as a handler parameter.
3. **`Cap<I>` (Live Authority):** An unforgeable runtime capability handle stored in the execution domain's protected capability table (`CapTable`). Each handle entry records:
   - `slot: u32` and `generation: u32` (incremented whenever a slot is revoked/reused so stale handles cannot hit a new object — ABA exclusion, `RFC 001 §11`);
   - `interface: String` (e.g., `"Log"`, `"Net"`);
   - `owner_actor: ActorId` (cross-actor handle injection without transfer is rejected with `WrongOwner`);
   - `revoked: bool` (checked on every host capability invocation);
   - `policy: CapPolicy` (e.g., mandatory log prefix, `max_message_bytes`, remaining call quota).

## 2. Deep single-shot handlers (`RFC 001 §4.1–§4.2`)

### 2.1. Typing rule for `handle expr with H`

Given:
- protected computation `expr` of type `T` and effect row $\rho_{\text{body}}$;
- handler `H` for declared effect `E`, covering every operation `op_i(p_1: A_{i,1}, ..., p_n: A_{i,n}) -> R_i` of `E`, plus an optional `return(v) => e_{\text{ret}}` clause (defaulting to the identity `return(v) => v` of result type `U = T`):

1. In `return(v) => e_{\text{ret}}`, `v: T` and `e_{\text{ret}}: U` with effect row $\rho_{\text{ret}}$.
2. In each operation clause `op_i(p_1, ..., p_n, resume) => e_i`:
   - `p_j: A_{i,j}` (propagating their ownership kinds);
   - `resume: Cont<R_i, U>` has ownership kind **`Affine`** (single-shot continuation accepting `R_i` and producing the handler's final type `U`);
   - `e_i` MUST have type `U` and effect row $\rho_i$.
   - Crucially (`RFC 001 §4.1`), `E` is **not** implicitly available to `e_i`; if `e_i` itself performs `E`, `E` enters $\rho_i$ and must be handled by an enclosing outer handler.
3. The composite expression `handle expr with H` has type `U` and effect row:

$$\rho_{\text{out}} = (\rho_{\text{body}} \setminus \{E\}) \cup \rho_{\text{ret}} \cup \bigcup_i \rho_i \cup \rho_{\text{args}}$$

where $\rho_{\text{args}}$ is the effect row of evaluating any handler constructor arguments `H(arg_1, ...)`.

### 2.2. Single-shot operational semantics and defense-in-depth

- **Deep handling:** When `perform E.op(v)` executes inside `handle expr with H`, evaluation captures the delimited frame stack between `handle` and `perform` as a single-shot continuation $k$. When the clause invokes `resume(r)`, **`H` remains installed** at the boundary of $k$ for all subsequent operations performed during the rest of $k$ (`RFC 001 §4.2`).
- **At-most-once resumption:**
  - **Static check:** `resume` is tracked as an `Affine` binding of type `Cont<R_i, U>`. Calling `resume(...)` marks it `Moved` (subsequent calls fail with `TypeError::DoubleResume`), branch divergence fails with `TypeError::InconsistentBranchConsumption` unless explicitly dropped via `drop(resume)`, and `resume` cannot be returned or captured in an escaping closure/data structure (`TypeError::ContinuationEscape`).
  - **Runtime check (`RFC 001 §15.1`):** Every runtime continuation object carries an independent `consumed: bool` cell and scope token. If an unchecked or malformed AST invokes a continuation twice or outside its handler activation, the evaluator traps immediately with `EvalError::DoubleResume` / `EvalError::ContinuationEscaped`.
- **Zero resumptions (early abort):** If an operation clause returns a value `u: U` without calling `resume`, the captured delimited frames are unwound with accounted local resource release, and `handle expr with H` finishes normally with value `u`.

## 3. Launch binding plan and manifest non-authority (`RFC 001 §4.3, §12, §13`)

### 3.1. Complete binding plan before entrypoint execution

An actor entrypoint `fn entry() -> {E_1, ..., E_k} Ret` cannot begin executing until the `Supervisor` verifies a `LaunchPlan`:

1. Every mandatory effect $E_j \in \{E_1, \dots, E_k\}$ is bound in `LaunchPlan.bindings` either to a pure handler in the module or to an adapter backed by a live `CapHandle` owned by the target actor (`LaunchError::MissingEffectBinding` otherwise, before a single instruction of `entry` runs).
2. If a manifest is supplied, `manifest.manifest_version == 1` (`ManifestError::UnsupportedVersion` otherwise, `MC-12.4`), `manifest.entry_code` matches the resolved `CodeID` of `entry` (`LaunchError::CodeIdMismatch`), and `manifest.requires_effects` covers $\{E_1, \dots, E_k\}$.
3. Requested budgets (`fuel_steps`, `max_call_depth`, `mailbox_messages`, `max_message_bytes`, `capability_slots`) do not exceed the supervisor's allocatable reserve (`LaunchError::BudgetDenied`); child exhaustion traps or refuses the child while preserving the supervisor's reserve.

### 3.2. Rights never come from the manifest (`MC-3.1`)

- `Manifest` parses strictly into `ManifestNeeds` (requested effect names and numerical limit requests).
- No field in `Manifest` can mint, name, or activate a `CapHandle`. Any unknown or authority-claiming key (such as `grant_capabilities` or `ambient_rights`) is rejected by the manifest parser (`ManifestError::UnknownOrForbiddenField`).
- A host capability operation `cap_log_write(cap, msg)` or `cap_net_fetch(cap, url)` succeeds **only** if `cap` resolves in the actor's `CapTable` to a non-revoked entry owned by that actor with matching interface, generation, and policy quota.

## 4. Local bounded IPC channels and contracts (`RFC 001 §7.2–§7.4`)

A `contract P` defines a finite state machine and bounded queue rules:

- `capacity: usize` (maximum queued messages, $\ge 1$);
- `max_bytes: usize` (maximum serialized payload size per message);
- `allow_caps: bool` (whether `Cap<I>` handles may travel inside payloads);
- `initial: StateName`, `terminal: StateName`;
- Transitions: in state `S`, `send Tag(PayloadType) -> NextState` and/or `close -> TerminalState`.

### 4.1. `try_send` atomic commit vs pre-commit rejection (`RFC 001 §7.3`)

`try_send(move ep, "Tag", move payload)` on `ep: Endpoint<P, S>` has **exactly two outcomes**:

1. **`Accepted(next_ep, receipt_seq)`:**
   - Preconditions verified **before commit**: receiver open and at current epoch, `queue.len() < P.capacity`, `encoded_size(payload) <= P.max_bytes`, and (if `payload` contains any `Cap<I>`) `P.allow_caps == true` and all nested handles are valid and owned by sender.
   - Commit atomically:
     - advances endpoint state `S -> NextState` with a fresh runtime endpoint generation (invalidating any stale alias of `ep`);
     - transfers ownership of all `iso<T>` and `Cap<I>` values inside `payload` from the sender to the channel queue (marking sender-side affine generations as moved, and reassigning `Cap` owner to the channel/recipient);
     - assigns monotonic per-channel FIFO sequence number `receipt_seq`.
2. **`Rejected(same_ep, original_payload, reason)`** (`QueueFull`, `TooLarge`, `PeerClosed`, `StaleEpoch`, `CapForbidden`):
   - No enqueue occurs.
   - `same_ep` remains in state `S` and `original_payload` (including all nested `iso<T>` and `Cap<I>` rights) remains owned and live for the sender.

## 5. External operation result model and `reconcile` (`RFC 001 §7.5`)

For external effects crossing an asynchronous or failure-prone boundary, outcomes are modeled by:

- `OpOutcome::NotStarted(reason)` — confirmed non-acceptance before commit (resource ownership may remain with or return to caller).
- `OpOutcome::Completed(value)` — confirmed execution outcome (including domain `Result::Err(...)`).
- `OpOutcome::OutcomeUnknown { op_id, cause }` — deadline expiry or peer disconnect where non-commit is unconfirmed.

**Normative `reconcile` rule (`RFC 001 §7.5`, revision 0.4):**
`reconcile(op_id, evidence)` **MUST NEVER** return exclusive ownership of an `iso` resource or exclusive device capability solely on a timeout or disconnect (`ReconcileEvidence::TimeoutOnly` keeps `OutcomeUnknown` and holds the resource accounted in escrow). Exclusive ownership returns **only** on `ReconcileEvidence::ConfirmedNotAccepted` or `ReconcileEvidence::FencedAtResource { new_epoch }`, and unresolved records consume a bounded reconciliation quota that rejects new admissions once full.
