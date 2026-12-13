# Marain M4 Actors, Bounded Mailboxes, Lifecycle Epochs, and Supervision

**Status:** M4 specification and crash-model contract (`402-MRN-0007`, `402-MRN-0008`, main task `402`).
**Normative basis:** [MIND CORE Constitution v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) (Articles 2, 3, 5, 6, 12) and [RFC 001 — Marain v0.4](../../constitution/EN/RFC_001_Marain_v0.4.md) §§6.2, 7, 12, 15, 15.1, 16.

## 1. Actor instances, epochs, and non-reentrancy (RFC 001 §7.1)

1. **Identity vs. instance:** A logical actor slot `ActorId(u32)` runs one incarnation at a time, identified by `(ActorId, Epoch(u64))` starting at `epoch = 1`.
2. **Non-reentrant execution:** Within a single actor instance, at most one message handler executes at a time over its isolated heap and capability table.
3. **Epoch fencing:** Restarting a failed actor or closing a lifecycle scope increments `epoch` (`epoch' = epoch + 1`). Every queued envelope, capability grant, and request `Ticket` records the exact `target_epoch`. Messages or replies bearing `epoch < current_epoch` are rejected with `ActorError::StaleEpoch` (`RFC 001 §7.5, §15 M4`).

## 2. Bounded FIFO mailboxes and single-commit `MOVE` (RFC 001 §7.2–§7.3, §15 M4)

Each actor mailbox has fixed `max_messages` ($\ge 1$) and `max_message_bytes`. Transferring an exclusive `ResourceId` from `(sender, s_epoch)` to `(receiver, r_epoch)` traverses four atomic phases:

```text
Phase 0 (SenderOwned)
   │  validate receiver alive, target_epoch == r_epoch,
   │  protocol state transition, bytes <= max_message_bytes,
   │  queue.len() < max_messages
   ▼
Phase 1 (ValidatedPreCommit) ──[FullQueue / TooLarge / StaleEpoch]──► Rejected (Sender keeps ownership)
   │
   │  SINGLE ATOMIC COMMIT POINT:
   │  remove from sender table + push FIFO envelope (seq, ticket_id, op_id)
   ▼
Phase 2 (CommittedInMailbox) ──[cancel_ticket BEFORE dequeue]────────► CancelledBeforeCommit (ownership -> Sender or DeadLetter)
   │
   │  ATOMIC DEQUEUE COMMIT:
   │  pop head of FIFO mailbox -> insert into receiver table
   ▼
Phase 3 (ReceiverOwned)      ──[cancel_ticket AFTER dequeue]─────────► CancelTooLate / OutcomeUnknown(op_id) (Receiver keeps ownership)
```

### 2.1. Global ownership conservation invariant

Across every reachable interleaving of sends, cancellations, timeouts, sender crashes, receiver crashes, and simultaneous dual crashes:

1. **No dual ownership (`owners <= 1`):** No `ResourceId` ever resides simultaneously in two actor tables, or in an actor table and a mailbox queue.
2. **No unaccounted loss:** Whenever `live_owners(res) == 0`, `res` MUST appear exactly once in either:
   - `ConsumedAccounted` (explicitly consumed by application logic),
   - `EscrowedUncertain` (awaiting `reconcile` after an interrupted external operation, `RFC 001 §7.5`), or
   - `DeadLetterAccounted` (drained by the owning supervisor when an actor crashed holding `res` locally or in its mailbox).

## 3. Request tickets, cancellation, and companion logging contract (RFC 001 §7.2, §7.5, §16)

### 3.1. Tickets and deadlines

Submitting a request produces `Ticket { ticket_id, op_id, caller, caller_epoch, target, target_epoch, deadline_ms }`:

- **Reply before deadline:** If `(target, target_epoch)` replies while live, the ticket resolves to `OpOutcome::Completed(reply)`. A reply arriving from a prior `epoch` is rejected with `ActorError::StaleEpoch`.
- **Cancellation at the commit boundary (`RFC 001 §15.1`):**
  - If the envelope is still in `Phase 2 (CommittedInMailbox)` (not yet dequeued), `cancel_ticket` atomically removes the envelope, returns exclusive payload ownership to `(caller, caller_epoch)` (or `DeadLetterAccounted` if caller is dead), and resolves the ticket to `OpOutcome::NotStarted("CancelledBeforeCommit")`.
  - If the envelope already reached `Phase 3 (ReceiverOwned)`, `cancel_ticket` **never** revokes exclusive ownership from the receiver; it returns `CancelResult::TooLate` and transitions an unresolved ticket on deadline expiry to `OpOutcome::OutcomeUnknown { op_id, cause: "CancelledAfterCommit" }`.

### 3.2. Closing RFC 001 §16 (unknown outcome in §12's logging contract)

RFC 001 §12's simplified WIT signature `append(msg: string) -> result<_, log-error>` lacked a representation for an undetermined append outcome when transport or peer failure occurs after submission. M4 closes RFC 001 §16 line 478 via the **Companion Audited Append Contract (`mind:restricted-log-v2`)**:

1. Every append carries a monotonic `operation_id: u64` and passes pre-commit adapter checks (`Revoked`, `TooLarge`, `QuotaExceeded`, `Denied`, `FullQueue`) **before** enqueue commit, proving `OpOutcome::NotStarted` on any pre-commit refusal.
2. Once committed by the log service, `(caller_actor, operation_id) -> LogReceipt { seq }` is recorded in a bounded deduplication ring (`max_dedup_records`).
3. If the caller's wait times out or disconnects before receiving the reply, the caller receives `OpOutcome::OutcomeUnknown { op_id, cause }` rather than `Err(Unavailable)`. Calling `reconcile_log(op_id)` queries the deduplication ring: if `op_id` committed, it returns `Completed(Ok(seq))` **without** appending a duplicate line; if confirmed unaccepted, it returns `NotStarted`.

## 4. Session protocol validation and cyclic-wait detection (RFC 001 §7.4, §15.1, §16)

1. **Local session state machine:** Each protocol session enforces declared transitions (for example `Idle --Open--> Ready --Write--> Ready --Commit--> Committed --Close--> Closed`). Any out-of-order operation is rejected before enqueue with `ProtocolError::InvalidSequence { current_state, op }`.
2. **Wait-for graph cycle detection:** Synchronous `await_ticket(caller -> target)` checks the runtime's directed wait graph $W$. If `target` already transitively waits on `caller` ($target \to^+ caller$), the wait is refused immediately with `ProtocolError::CyclicWait { cycle }` rather than deadlocking both actors.
3. **Scope of guarantee (`RFC 001 §7.4`):** Wait-graph cycle rejection prevents synchronous ticket cycles inside one M4 runtime domain; it does not claim global deadlock freedom or liveness across arbitrary asynchronous multi-channel compositions (deferred to M7 model checking).

## 5. Supervision, restart budgets, and recoverer's reserve (RFC 001 §6.2, §7.1, §15.1)

1. **Partitioned supervisor reserve:** A supervisor partitions its CPU fuel and memory pools into:
   - `recoverer_reserve` (reserved exclusively for crash cleanup, dead-letter draining, and recovery steps — **never** allocatable to child actors), and
   - `child_pool` (from which child `ActorQuota { fuel, memory_bytes, mailbox_capacity }` admissions are deducted).
   Overloading or exhausting any number of child actors leaves `recoverer_reserve` 100% intact (`RFC 001 §15.1 Memory/CPU`).
2. **Bounded restart window -> quarantine:** Each supervised child has `RestartPolicy { max_restarts: 3, window_ms: 60_000 }`. When a child traps or exhausts its quota:
   - the supervisor consumes a bounded recovery step from `recoverer_reserve` to drain the child's local resources and mailbox into `DeadLetterAccounted`;
   - if fewer than `max_restarts` crashes occurred within `window_ms`, the child restarts cleanly at `epoch + 1`;
   - on exceeding `max_restarts` within `window_ms`, the child enters `ActorLifecycle::Quarantined` and refuses further restarts or messages.
3. **Supervisor failure cascade:** Terminating or faulting a supervisor cascades deterministically across all child actors and sub-supervisors in its lifecycle scope, accounting every resource and leaving zero detached tasks (`RFC 001 §7.1`).
