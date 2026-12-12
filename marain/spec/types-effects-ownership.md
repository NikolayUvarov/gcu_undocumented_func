# Marain M0 Types, Effect Rows, and Ownership Rules

This document defines the static type, effect, ownership, and error rules enforced by `marain/src/check.rs` (`400-MRN-0001`, `400-MRN-0003`) in accordance with RFC 001 §3–§6 and §15.1.

## 1. Core types

1. **Primitives (`Val` ownership kind):**
   - `Unit` (sole value `()`), `Bool` (`true`, `false`).
   - Fixed-width integers: `U8`, `U16`, `U32`, `U64`, `I32`, `I64`. Core omits floating-point numbers (`RFC 001 §3.2`).
   - `Bytes` (immutable byte sequence), `String` (validated UTF-8 text; never implicitly coerced to or from `Bytes`), `Cid` (content identifier value; holding a `Cid` grants zero authority to read or execute, `RFC 001 §9`).
2. **Built-in parametric data types:**
   - `Option<T>` with constructors `None` and `Some(T)`.
   - `Result<T, E>` with constructors `Ok(T)` and `Err(E)`.
   - `List<T>` (bounded immutable/owned sequence constructed via Core standard operations with explicit length bounds, `RFC 001 §3.1`).
3. **Nominal user declarations:**
   - `record R<T1, ...> { f1: A1, f2: A2, ... }`: product type with named fields; duplicate field names are rejected.
   - `enum E<T1, ...> { V1, V2(B1, ...), ... }`: sum type; `match` expressions over enums, `Option`, `Result`, and `Bool` MUST be exhaustive (either covering every constructor or providing a catch-all variable/`_` arm).
   - `resource Res`: nominal opaque affine resource type.
4. **Function types:**
   - `fn(T1, ..., Tn) -> {Row} U`: carries its latent effect row `{Row}` (`RFC 001 §3.1–§3.2`). A closure capturing affine or linear bindings inherits the strongest captured ownership kind (`Affine` or `Linear`), so calling or dropping a resource-capturing closure follows the exact same ownership rules and cannot duplicate captured authority.

## 2. Algebraic effect rows and polymorphism

An effect row has the canonical form:

$$\rho = \{ E_1, \dots, E_k \mid \varepsilon^? \}$$

where $\{E_1, \dots, E_k\}$ is a sorted duplicate-free finite set of declared `effect` names and $\varepsilon^?$ is an optional in-scope effect-row parameter (`RFC 001 §3.2`).

### 2.1. Purity and subtyping (row inclusion)

- `{}` is the empty closed row. Purity means absence of observable external effects in the language model; CPU/memory consumption and potential non-termination or arithmetic traps remain subject to runtime budgets (`RFC 001 §3.2`).
- **Effect inclusion ($\rho_1 \subseteq \rho_2$):** A sub-expression requiring row $\rho_1 = \{S_1 \mid \varepsilon_1^?\}$ is admissible inside a context permitting row $\rho_2 = \{S_2 \mid \varepsilon_2^?\}$ iff:
  1. $S_1 \subseteq S_2$, and
  2. either $\varepsilon_1^? = \text{None}$, or $\varepsilon_1^? = \varepsilon_2^?$.
- **No hidden authority via effect variables (`RFC 001 §3.2`):** An uninstantiated rigid effect parameter `e` is distinct from every concrete effect `Log`, `Net`, etc. Performing `Log.write(...)` inside `fn f<effect e>() -> {e} Unit` is **rejected** unless `Log` is explicitly listed (`{Log | e}`).
- **Exported/top-level signatures:** Every top-level `fn` declares its effect row explicitly (`-> {} T` when omitted in internal shorthand, normalized to explicit `-> {} T` in pretty-printing and canonical Core IR). Any unhandled effect performed or called inside the body that is not in the function's declared row is rejected with `TypeError::UndeclaredEffect`.

### 2.2. Polymorphic instantiation

Calling `map<T, U, effect e>(xs, f)` where `f: fn(T) -> {Log, Store} U` substitutes `e := {Log, Store}` into `{e}`, yielding call effect `{Log, Store}`. Substituting `{Log | e2}` into `{Store | e1}` merges the concrete sets (`{Log, Store | e2}`).

## 3. Ownership and resource types (`RFC 001 §5`)

Every resolved type `T` belongs to exactly one of three ordered ownership kinds:

$$\text{Val} < \text{Affine} < \text{Linear}$$

with a fourth orthogonal non-storable view category, **Lexical Borrow (`Borrow`)**, for `ref<T>`.

| Type form | Kind | Static and runtime rules |
|---|---|---|
| Primitives, pure `fn` without affine captures | `Val` | Implicitly copyable and droppable. |
| `val<T>` | `Val` | **Authority-free invariant:** `T` MUST have kind `Val` and contain no `ref<U>`. `val<Cap<I>>`, `val<iso<U>>`, `val<Endpoint<P,S>>`, or `val<RecordWithCap>` is **statically rejected** (`TypeError::HiddenAuthorityInVal`, `RFC 001 §5, §15.1`). |
| `iso<T>` | `Affine` | Exclusively owned graph (`iso_new(v)`). Consumed on `move`; implicit copy rejected. `freeze(move x)` yields `val<T>` **only** when `T: Val`; `iso_into(move x)` extracts `T`. |
| `Cap<I>` | `Affine` | Opaque authority over effect/service interface `I`. Has **no constructor** in Marain source; cannot be cast from `U64`, `Bytes`, `Cid`, or a manifest (`MC-3.1`, `RFC 001 §5`). Implicit copy rejected; scope-exit drop releases only the local handle. |
| `MemoryObject<Mode>` | `Affine` | `Mode` MUST be one of `COPY`, `MOVE`, `SHARE_RO`, `LEASE`. **`MemoryObject<SHARE_RW>` is rejected in Core MVP** with a diagnostic citing `RFC 001 §5` and `MC-2.6` (`TypeError::ShareRwProhibited`). |
| `Cont<A, B>` (`resume`) | `Affine` | Single-shot handler continuation (`RFC 001 §4.2`). Calling `resume(a)` consumes it (`1` call); `0` calls cleanly aborts the handled computation; `2+` calls or capturing `resume` outside the handler clause is rejected (`TypeError::DoubleResume`, `TypeError::ContinuationEscape`). |
| `Endpoint<P, S>` | `Linear` if `S != P.terminal`, else `Affine` | Protocol channel endpoint (`RFC 001 §5, §7.2–§7.4`). While in a non-terminal protocol state, it MUST be explicitly transitioned or closed (`UnconsumedLinear` / `CannotDropLinear` if forgotten or passed to `drop`). Once transitioned to `P.terminal` (`Closed`), it may be dropped. |
| `linear<T>` | `Linear` | Explicit must-consume obligation wrapper (`linear_new(v)`, `linear_into(move x)`). Cannot be dropped silently or via `drop(...)`. |
| `Option<T>`, `Result<T,E>`, `List<T>`, `record`, `enum`, closure | $\max(\text{member kinds})$ | Propagates `Affine` or `Linear` automatically: a record holding `Cap<Log>` is `Affine`; `Result<Endpoint<P, Open>, Err>` is `Linear`. |
| `ref<T>` | `Borrow` | Temporary lexical borrow created by `borrow(x)`. Cannot be moved into records, enums, lists, closures, `iso`, `val`, channel messages, return values, or outer block results, and cannot stay live across `perform` (`TypeError::EscapingBorrow`, `TypeError::BorrowAcrossSuspension`). |

## 4. Static ownership tracking and branch agreement

Each local binding `x` in the checker carries state:

- `Live { active_borrows: usize }`
- `Moved { moved_at: Span }`

### 4.1. Consumption, borrowing, and explicit `move`

1. **Reading a `Val` binding:** Permitted whenever `Live`; state stays `Live`.
2. **Transferring an `Affine` or `Linear` binding `x`:**
   - Passing a named variable `x` by value into a function argument, constructor, return value, or `let y = move x` REQUIRES the explicit `move x` form (`TypeError::MissingMoveAnnotation` if `move` is omitted). Fresh rvalues (`iso_new(...)`) are unaliased temporaries and transfer directly.
   - Built-in consumption forms `drop(x)` (permitted for `Val` and `Affine`, rejected for `Linear` with `CannotDropLinear`), `freeze(move x)` / `freeze(x)`, and `resume(v)` consume their target directly.
   - When `x` is consumed:
     - If `x` is already `Moved { moved_at }`, reject with `TypeError::UseAfterMove` (or `TypeError::DoubleResume` when `x` is a handler continuation).
     - If `x` has `active_borrows > 0`, reject with `TypeError::MoveWhileBorrowed`.
     - Otherwise transition `x` to `Moved { moved_at: current_span }`.
3. **Lexical borrowing (`borrow(x)`):**
   - Requires `x` to be `Live` (if `Moved`, reject with `UseAfterMove`).
   - Increments `x.active_borrows` for the lexical lifetime of the borrow (either the single call expression `read_fn(borrow(x))` or the lexical scope of `let r: ref<T> = borrow(x); ...`, releasing `active_borrows` when `r`'s block exits).
   - While any borrow `r: ref<T>` is live in scope, performing an effect (`perform E.op(...)`) is rejected (`TypeError::BorrowAcrossSuspension`, `RFC 001 §5`: *"does not survive suspension"*).
   - A block, function, or closure whose result type contains `ref<T>` referencing a local or outer binding beyond a single call argument is rejected (`TypeError::EscapingBorrow`).

### 4.2. Branch agreement across `if` and `match`

Let $B_1, \dots, B_m$ be the non-diverging arms of an `if` (an `if` without `else` has an implicit `else { () }` arm) or `match` expression (arms ending in `return ...` or `trap(...)` diverge and have bottom type `Never`).

- Before terminating via `return`, every currently `Live` outer `Linear` binding MUST have been consumed (`TypeError::UnconsumedLinear`).
- Across all non-diverging arms $B_1, \dots, B_m$, for every outer non-copyable (`Affine` or `Linear`) binding `x`:
  - Either `x` is `Moved` in **every** non-diverging arm, or `x` remains `Live` in **every** non-diverging arm.
  - If one non-diverging arm consumes `x` and another leaves `x` `Live`, the checker rejects the branch with `TypeError::InconsistentBranchConsumption` (requiring explicit `drop(x)` in arms that discard an `Affine` resource, or an explicit transition in arms handling a `Linear` resource).
- At the end of a lexical block or function body:
  - Any `Live` local `Linear` binding is rejected (`TypeError::UnconsumedLinear`).
  - Any `Live` local `Affine` binding is released with accounted local cleanup (`0` consumption on all paths is valid for `Affine`).

## 5. Errors: `Result<T, E>` vs `Trap` (`RFC 001 §3.1`)

1. **Expected domain and policy failures (`Result<T, E>`):** Denial of a right (`Denied`), capability revocation (`Revoked`), quota/rate refusal (`QuotaExceeded`), size refusal (`TooLarge`), queue full (`Rejected(..., QueueFull)`), and checked arithmetic (`checked_add`, `checked_sub`, `checked_mul`) return explicit typed values.
2. **Invariant and arithmetic faults (`Trap`):**
   - Ordinary `+`, `-`, `*`, `/`, `%` on fixed-width integers have deterministic overflow/zero-divisor checks independent of host `debug`/`release` build flags (`RFC 001 §3.1`): overflow or division by zero raises `EvalError::Trap(TrapKind::IntegerOverflow | TrapKind::DivisionByZero)`.
   - `wrapping_add`, `wrapping_sub`, `wrapping_mul` have explicit $2^w$ modular semantics and never trap.
   - Explicit `trap("reason")` has static bottom type `Never` and terminates the actor evaluation with `EvalError::Trap(TrapKind::Explicit(reason))`, triggering accounted cleanup. A trap is never treated as proof that prior external effects were rolled back (`RFC 001 §3.1`).
