# 801-EFF-0039 — Keep the heartbeat independently scheduled during transfers

Type: feature · Owner: EFF · Priority: P1 · Status: in progress (2026-12-17) · Blocked by: — (801-KRN-0333 and 801-NET-0110, its blockers, are done; the worker's ends and the gateway's abandoned transfer in `main` 5b5eded3d, 2026-12-17) · Roadmap: V / 801 S5 and S7; 750 independently scheduled heartbeat · Constitution: MC-11.5, MC-12.1, MC-12.3

## Problem

This takes KRN's November 17 request from `requests-EFF.md`: a 29 MB DEXP update went about eight minutes without a heartbeat. EFF-0037 resumes interrupted incoming bytes and refreshes local liveness on authenticated progress; neither action sends independently scheduled heartbeats. A successful H5 update therefore does not close this requirement.

The current session performs download, gateway writes and TLS reconnects synchronously. A worker needs its own TLS session: `tls::Service::session` binds it to the caller PID. Sharing the parent's numeric session ID is invalid. On a one-CPU guest the existing NOTICE worker occupies the sole index allowed by `kernel::Scheduler::worker_start`. TLS itself handles requests in one service loop, and `ConnectPins` performs a synchronous handshake; a second client alone cannot establish heartbeat periods while that service is blocked.

## Plan

1. Resolve [KRN worker-capacity request](requests-KRN.md#effector-heartbeat-worker-on-one-cpu-eff-2026-12-08) and [NET TLS progress request](requests-NET.md#effector-heartbeat-progress-beside-a-tls-connect-eff-2026-12-08) with their owners. EFF does not alter those owners' code or the syscall ABI.
2. Designate a single heartbeat sender with its own pinned TLS session and only the required network/parser/TLS capabilities. It must not receive journal, gateway, update or file-writing authority.
3. Publish a bounded, consistent state snapshot before entering a blocking action: identity, busy command/action, start time, load and stopping. Return authenticated acceptance/liveness to the parent; journal and command ACK stay parent-owned.
4. Preserve the independent stop-notice path, its two-second shutdown contract and final heartbeat. Prevent an ordinary heartbeat after shutting_down. Handle worker exit/restart without two senders or a stale busy snapshot.
5. Use existing truthful busy fields. Add a receiving state only if the actual server contract supports it; version an interface if changing it. Validate slow transfer, delayed gateway write, TLS reconnect, one CPU, trial hold, and shutdown with deterministic fixture faults.

## Acceptance criteria

- [x] During a fixture download lasting more than two configured heartbeat periods, every period has a heartbeat and the correct busy command; the final file still has its original size and digest.
- [ ] Delayed gateway writes and a separately stalled TLS connect do not silently suspend the promised heartbeat schedule; any bounded service limitation is explicit in the interface/profile and tested.
- [x] One CPU retains both heartbeat progress and the independent stop notice without privilege or task-quota bypass.
- [x] Stop during transfer, handshake and worker failure sends no regular heartbeat after shutting_down and preserves the existing shutdown bound.
- [ ] Trial journal holds, command idempotence and saved answers are unchanged; native x86/aarch64 and affected host checks pass on the stated configuration.

## Progress

2026-12-08: source/ownership analysis only. No worker implementation, scheduling guarantee, protocol change or new hardware result is claimed. Existing EFF-0037/0038 work can land independently; this task remains blocked on the owners' design decisions.

## Related

- [801](801-the-bench-stays-manageable.md)
- 801-EFF-0037 (resumption); 801-EFF-0038 (trial journal hold)
- [801-EFF-0036](801-EFF-0036-the-last-heartbeat-however-a-request-hangs.md)
- `effector/src/workers.rs`, `effector/src/main.rs`, `tls/src/main.rs`, `kernel/src/scheduler.rs`

## Progress — 2026-12-16, the heartbeat worker

Taken again by the standing owner's session for MOB's POCO reports, which asked on 12-15 and 12-16 (`issues/requests-EFF.md`, "POCO C40 update heartbeat while receiving and staging"). Both blockers are done: 801-KRN-0333 (two workers on one CPU) and 801-NET-0110 (the client handshake stepped).

- **The worker** (`effector/src/beat.rs`, `workers.rs` `BEAT`) is a copy of the agent holding only copies of the session's flow, `tls` and `parse` clients, plus a page it shares with the session. It has no journal, gateway, update or file client.
  - It opens its own TLS session, pinned as the session's is, and sends the session's heartbeat body every `HEARTBEAT_MS`.
  - **When it sends:** only while the session is held in an action (`act`), and only while its progress is fresh. Progress is bytes moved on the session's TLS session; with none for 60 s the session counts as held and the worker sends nothing, so a hung session is not shown alive.
- **The body.** The session writes it before the action: the same fields, with `busy` naming the command in hand, and no `agent_time`, which would be stale.
- **Stopping.**
  - **On `init`'s stop notice,** the session sets the page's stop word. It waits up to 1 s for a request of the worker's that is on the way, then sends its `shutting_down`. The worker sends nothing after the stop word and ends.
  - **Before a restart it knows of** (`last_heartbeat`), the session quiets the worker in the same way.
  - **The remaining bound:** a worker's request still on the way after 1 s is said in the log. It is not stopped.
- **Unchanged:** one operation at a time, redelivery, the journal, the saved answers and the session's own schedule. The worker's heartbeats are real heartbeats from the machine; no busy operation is counted as one, and the server's timeout is not touched.
- **Tests:**
  - **Host:** the settings' encoding (`tests/effector_beat_host.rs`).
  - **QEMU:** the `effector` suite's slow delivery, eight 64 KiB pieces 1.5 s apart, about 10 s. Heartbeats must come at most 4 s apart and name the command busy, and the file must arrive whole.
- **The updater's state** (MOB's frost case, 12-16). After a restart, the session's loop asks for the updater's state through the gateway (`update_step`, `look_at_updates`), and a busy updater answers late: on the POCO it was keeping the release in the store for about 50 s.
  - Those calls now hold the worker too.
  - A wait over 2 s is logged on both sides: `EFFECTOR: THE UPDATER'S STATE TOOK N MS; THE HEARTBEAT WORKER SENT M MEANWHILE` and `[EFFECTOR_GW] THE UPDATER'S STATUS TOOK N MS`.
- **Left:**
  - the POCO's own numbers for that wait (MOB);
  - a stop during a transfer, in QEMU. The `effector` suite's stop with a hung poll passes with the worker running;
- **Passed (LEG9, QEMU, 2026-12-16):**
  - `--suites effector,effector-update` on x86_64 and aarch64;
  - `effector` on one x86 CPU, where the slow delivery saw 8 worker heartbeats, at most 1.6 s apart;
  - the POCO itself (MOB).

## Progress — 2026-12-17, the worker's ends

This replaces the 1 s wait and the "remaining bound" of 2026-12-16's stopping.

- **The stop no longer waits for the worker.** The session's stop word (or its quiet word before a restart it knows of) and the worker's on-the-way word are fenced on both sides, so the worker starts no request after the stop, or the session sees its request on the way. A request already on the way is ended with the worker (`Pool::end_beat`, `mind::control::kill` of the session's own descendant, no control privilege) before the session's `shutting_down`. Log: `THE HEARTBEAT WORKER'S REQUEST WAS ON THE WAY: THE WORKER ENDED FIRST`.
- **Residual, not tested:** bytes of a worker's heartbeat already handed to TCP before the kill could in principle arrive after the session's `shutting_down`, which goes on another connection, if TCP has to retransmit them.
- **A worker that ends otherwise** (killed, or a fault) is started again 5 s later, from the session's loop once the action is over. The pause doubles to 10 minutes while it keeps ending, and goes back to 5 s after a worker that ran 10 minutes. Within the action it ended in, there are no more heartbeats (the stated bound, [docs/effector/protocol.md](../docs/effector/protocol.md)).
- **Found by the new stop in a delivery: the gateway kept a stopped session's transfer.** Every later transfer was then refused `busy` until the gateway restarted, after any agent restart in a transfer, not only since this task. The gateway now remembers the PID that opened a transfer. When another session calls and the opener no longer runs, it drops the transfer, discards its temporary file and audits it `abandoned` (`drop_abandoned`; host test in `tests/effector_gateway_host.rs`).
- **The fixture:** `stall_handshake` (one connection waits before its TLS handshake), `beats_total` and `beats_since`, with their own test in `tests/effector_server_test.py`.
- **QEMU, the `effector` suite's `effector_beat_stops_check`:**
  - the worker killed from the shell in a slow delivery: the delivery whole, the worker started again after 5 s, the next delivery with 7–8 of its heartbeats and no second sender;
  - `init`'s stop while the worker sends: `ENDED WITHIN THE NOTICE`, `shutting_down` the last heartbeat;
  - `init`'s stop while the worker's new connection waits 8 s before its handshake: the worker ended first, the session's `shutting_down` sent on its own new connection within the notice, nothing after the wait. So `tls` served another session's handshake while one hung (801-NET-0110);
  - each delivery the stops cut short, delivered again, is done whole.
- **Passed (LEG9, QEMU, 2026-12-17, branch `claude/801-EFF-0039-stop-during-transfer`):**
  - `--suites effector` on x86_64 and aarch64, with 4 CPUs and with 1 CPU each;
  - `--suites effector-update,iso` on x86_64 and aarch64;
  - the fixture's tests and `effector_gateway_host`.
- **Left:**
  - a gateway write delayed by injection, in QEMU. The worker sends during gateway calls (the updater's state, deliveries' writes), but no delay was injected;
  - the POCO's numbers for the updater's wait (MOB);
  - hardware evidence of the stops.

## Landed — 2026-12-17

`claude/801-EFF-0039-stop-during-transfer` 382700071525 landed in `main` `5b5eded3d` (KRN's answer `LANDING/2026-12-17T1459Z-KRN-landed-c834288d.md`). The task stays open for what the 2026-12-17 progress lists as left. The test logs of that progress are kept on LEG9 in `~/.local/share/mind-eff/eff39-evidence/`.
