# 801-NET-0110 — A TLS client's connect and handshake taken in steps, as a served one's, so no session waits on another's peer

**Type:** `tls`, `tls.wit` · **Owner:** `NET` · **Priority:** P1 · **Status:** planned (2026-12-09) · **Blocked by:** — · **Main task:** [801](801-the-bench-stays-manageable.md), for EFF's 801-EFF-0039 · **Constitution:** MC-2.5, MC-12.4, MC-12.7

## Problem

EFF's request of 2026-12-08 (`requests-NET.md`, "Effector heartbeat progress beside a TLS connect"):

- `tls` serves its requests one at a time. Every `connect*` (`connect`, `connect-pinned`, `connect-pins`, `connect-alpn`) runs `socket::tcp_connect` and then `Session::handshake` inside the call, until its deadline (100 ms to 60 s), sleeping 2 ms whenever the peer has sent nothing.
- So one client's slow or stalled connect holds every other session's `send` and `receive` for up to 60 s.
- The Effector agent's heartbeat in a worker of its own (801-EFF-0039, with 801-KRN-0333's second worker on one CPU) would still wait behind the agent's own reconnect.
- The server role already avoids this. `served` takes an accepted session's handshake as far as the peer's bytes allow and answers `again` meanwhile (1.3, 110-NET-0069).

## Plan (NET's design; not made yet)

1. **`tls.wit` 2.0.** A connect no longer finishes in its call.
   - **`connect*`:** checks its arguments, starts the TCP connect through the client's flow, and answers at once.
   - **`connected(session)`:** takes the TCP connect and then the handshake as far as the socket and the peer allow. It answers `again` while either goes on, then the peer or the error once. The error is `timeout` past the deadline the connect gave.
   - **`send` and `receive`** answer `again` before the handshake is done, as for a served session.
   - 1.x clients are refused with a message naming the version: no service reads both.
2. **`socket.wit`.** A TCP connect that answers before it is established, with a state to ask, if `tcp-connect` (2.12) cannot already serve this. Otherwise `tls` keeps its own wait on that answer outside its loop.
3. **`libmind`'s client keeps the blocking shape** for the callers that want it. It calls `connect`, then `connected` until done, sleeping between, on the caller's side: `download`, `get`, `updater`, `effector`, `timed`, `webcheck`, the shell's `net` and `improve`.
4. **The bound:** a call into `tls` does one step of one session, at most one `pump` and one `fill`, so an established session's `send` or `receive` waits at most one other request's step, not a handshake.
5. **Tests:**
   - Host: a stalled connect and an established session served in turn, the established one progressing at every turn; the stalled one times out at its deadline; PID ownership and cleanup.
   - QEMU: the network suites' TLS checks on both architectures.

## Acceptance criteria

- [ ] `tls.wit` 2.0 generated and committed; `tls` and every client built for x86 and aarch64.
- [ ] Host test: two clients, one connect stalled to its deadline while the other's `send`/`receive` progress at each turn; cancellation, PID ownership and cleanup.
- [ ] The QEMU network groups pass on both architectures (the landing gate).

## Related

- 801-EFF-0039: the heartbeat during transfers (EFF's).
- 801-KRN-0333: two workers on one CPU.
- 110-NET-0069: the server role's stepped handshake.
