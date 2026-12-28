# 750-EFF-0050 — A LAN session admitted once for N minutes (direct_session_v1)

**Type:** session, gateway, IDL (`effector.wit` 2.5) · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** — (the server's side is its task 121, live on hesere 1.2.0.282 since 2026-12-19) · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-3.11, MC-6.7, MC-7.1, MC-10.3, MC-11.6, MC-12.1, MC-12.3

**Asked by:** the maintainer, 2026-12-19. Admitting every single-use LAN operation through the server costs too much for bench work. Open a slot for local operations for N minutes, 180 by default, instead.

## Problem

- [750-EFF-0046](750-EFF-0046-single-use-lan-operations.md)'s direct_v1 takes one admitted server operation per local `exec`, `put` or `get`. That is a round trip through the server, its admission and the owner's approval each time.
- The bench's work on our LAN runs many of them in a row.

## Plan

The contract, as filed with the server (`direct_session_v1`, an extension of its `docs/direct-lan.md`):

1. **The opening.** The server admits one operation, action `direct_session_v1`. Its `direct` object holds:
   - `peer`, `certificate_sha256`, and `key_sha256` (the SHA-256 of the session's 32-byte key);
   - `minutes` (default 180);
   - `ops`, a subset of `exec`, `put` and `get`.
2. **The owner's word.** `direct-session N` in the policy: sessions of at most N minutes (1 to 720), beside `direct on`.
   - The gateway says N to the session (`effector.wit` 2.5's `direct-session-minutes`; 0 means none).
   - The session's length is the smaller of the server's `minutes` and N.
   - Without the word the operation is refused `direct_not_authorized`.
3. **The session is the agent's operation while it lasts.**
   - The heartbeat worker shows it `busy`. Other commands wait, or the executor closes it early.
   - The listener on the owner's address and port takes the peer alone, one connection per request.
4. **A request:** `POST /direct/{session}/{seq}` with:
   - the session key (`X-Effector-Local-Key`);
   - `X-Effector-Direct-Op: exec | put | get`;
   - the operation's own headers: `X-Effector-Command` for `exec`; `X-Effector-Path` for `put` and `get`, with `X-Effector-Sha256` and `X-Effector-Overwrite` for `put`.

   `seq` rises strictly within a session. Each operation goes through the gateway and the owner's policy as an ordinary one does, audited under the session's command.
5. **The server's authority** is asked every 30 s (`direct_check`), and before a delivery is committed. A refusal, init's stop or the end of the minutes closes the session.
6. **Events.** At most every 5 s the agent reports the operations done since the last report: `direct_events` on `/api/commands/ack`, best effort. The report has no file bytes.
7. **The final answer:** the counts and the reason the session ended, acknowledged as usual.
8. **The heartbeat's offer** says `session: true` when the owner allows sessions.

## Acceptance criteria

- [x] **Host tests:**
  - the policy's word;
  - the request head of a session (key, `seq`, the operation and its headers, refusals);
  - the minutes' bound;
  - the poll's `minutes` and `ops`;
  - the events' JSON;
  - the gateway's answer to the session alone.
- [x] **QEMU, x86_64 and aarch64, against the fixture:** one session, opened once, serves the following without another server operation:
  - `exec health`;
  - a 1 MiB put and its get, SHA-256 equal;
  - a wrong key refused 403, with the session going on;
  - a replayed `seq` refused;
  - a path outside the roots refused and audited.

  Also checked:
  - the events reach the fixture without file bytes;
  - a revocation ends the session within 30 s, with its final ACK;
  - minutes above the owner's word are cut to it;
  - without the word the session is refused;
  - the heartbeat names the session `busy`.
- [ ] **Hardware (UN-F9B or the A733's MIND boot):** the same, reported apart (MC-12.1).
- [x] **The server's side** took the contract as its task 121, `1cee6127e7d2`, hesere 1.2.0.282. It added the acceptance ACK and the 90 s silence rule, which the agent follows since 2026-12-19.

## Related

[750-EFF-0046](750-EFF-0046-single-use-lan-operations.md) (direct_v1), [knowledge/16](../knowledge/16-effector-direct-lan.md), [docs/effector/protocol.md](../docs/effector/protocol.md).

## Progress — 2026-12-19

Made on `claude/750-EFF-0050-direct-session`.

- **Policy:** `direct-session N`.
- **IDL:** `effector.wit` 2.5, `direct-session-minutes`.
- **The agent:**
  - serves the session (`direct_op.rs`), sharing direct_v1's delivery and collection;
  - the heartbeat offers `session: true`;
  - sends the acceptance with its end, and the events;
  - ends the session on a refusal, or after 90 s without an answer.
- **Tests:**
  - **Host:** `effector_policy`, `effector_gateway`, `effector_direct`, `effector_wire` and the fixture's own.
  - **QEMU** (`--suites effector-direct`, LEG9, e9687fa48): passed on x86_64 and aarch64, with everything the criterion names, plus the acceptance 30 minutes on and a 45 s outage the session outlived.
  - **`--suites effector`** passed on x86_64 and aarch64 at 1433b0b81.
- **Found on the way:** sharing the delivery added a frame. A `direct_check` that connected again mid-delivery then faulted at the 64 KiB stack's guard (vector 14), and the 100 MiB direct_v1 put hung. The receive buffer is now on the heap (1433b0b81).
- **Left:** hardware; the agent's release on a MIND machine with the owner's words.

