# 801-EFF-0039 — Keep the heartbeat independently scheduled during transfers

Type: feature · Owner: EFF · Priority: P1 · Status: blocked, design recorded (2026-12-08) · Blocked by: KRN service-worker capacity and NET TLS scheduling requests below · Roadmap: V / 801 S5 and S7; 750 independently scheduled heartbeat · Constitution: MC-11.5, MC-12.1, MC-12.3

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

- [ ] During a fixture download lasting more than two configured heartbeat periods, every period has a heartbeat and the correct busy command; the final file still has its original size and digest.
- [ ] Delayed gateway writes and a separately stalled TLS connect do not silently suspend the promised heartbeat schedule; any bounded service limitation is explicit in the interface/profile and tested.
- [ ] One CPU retains both heartbeat progress and the independent stop notice without privilege or task-quota bypass.
- [ ] Stop during transfer, handshake and worker failure sends no regular heartbeat after shutting_down and preserves the existing shutdown bound.
- [ ] Trial journal holds, command idempotence and saved answers are unchanged; native x86/aarch64 and affected host checks pass on the stated configuration.

## Progress

2026-12-08: source/ownership analysis only. No worker implementation, scheduling guarantee, protocol change or new hardware result is claimed. Existing EFF-0037/0038 work can land independently; this task remains blocked on the owners' design decisions.

## Related

- [801](801-the-bench-stays-manageable.md)
- 801-EFF-0037 (resumption); 801-EFF-0038 (trial journal hold)
- [801-EFF-0036](801-EFF-0036-the-last-heartbeat-however-a-request-hangs.md)
- `effector/src/workers.rs`, `effector/src/main.rs`, `tls/src/main.rs`, `kernel/src/scheduler.rs`
