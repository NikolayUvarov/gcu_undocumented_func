# 801-NET-0110 — A TLS client's connect and handshake taken in steps, as a served one's, so no session waits on another's peer

**Type:** `tls`, `tls.wit` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** [801](801-the-bench-stays-manageable.md), for EFF's 801-EFF-0039 · **Constitution:** MC-2.5, MC-12.4, MC-12.7

## Problem

EFF's request of 2026-12-08 (`requests-NET.md`, "Effector heartbeat progress beside a TLS connect"):

- `tls` serves its requests one at a time. Every `connect*` (`connect`, `connect-pinned`, `connect-pins`, `connect-alpn`) runs `socket::tcp_connect` and then `Session::handshake` inside the call, until its deadline (100 ms to 60 s), sleeping 2 ms whenever the peer has sent nothing.
- So one client's slow or stalled connect holds every other session's `send` and `receive` for up to 60 s.
- The Effector agent's heartbeat in a worker of its own (801-EFF-0039, with 801-KRN-0333's second worker on one CPU) would still wait behind the agent's own reconnect.
- The server role already avoids this. `served` takes an accepted session's handshake as far as the peer's bytes allow and answers `again` meanwhile (1.3, 110-NET-0069).

## Plan (NET's design)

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

## Made (2026-12-09, on `claude/801-NET-0110-a-client-handshake-stepped`)

The plan was made with three changes of detail, decided while making it.

**1. The calls are named `start*`, not `connect*`.** A call that answers before the connection is made is not called `connect`.
- `tls.wit` 2.0 has `start`, `start-pinned`, `start-pins` and `start-alpn`, with the 1.x arguments; each answers `result<_, error>` at once.
- `connected(session)` steps the connection, as planned.
- `mind::tls`, a new module of `libmind`, re-exports the generated client. Beside it, it keeps `connect`, `connect_pinned`, `connect_pins` and `connect_alpn` with their 1.x signatures: start, then ask `connected` every 2 ms.
- So each calling program changes one line, its import, and nothing else: `download`, `effector`, `get`, `improve`, `timed`, `updater`, `webcheck` and the shell's `https`.
- `httpd`, which only serves, keeps the generated client.

**2. `socket.wit` 2.13 (plan point 2): `tcp-connect` answers only once it is set up,** so it cannot serve this.
- `tcp-open` begins the connection under the same rules, policy and charges, and answers at once with the socket.
- `tcp-opened` says `again` while it is being set up, `refused` once the peer refused or reset it, and ok once set up.
- In `netstack`, `tcp-connect` and `tcp-open` share one `begin`.

**3. Point 4, the bound per call, holds in this form:** a call to `connected` asks the stack once, then takes the handshake as far as the bytes that have arrived allow, as `served` does, and waits for none.

**What the `tls` service does now:**
- **`start`** checks what `connect` checked (entropy, the name, the device's right, the pins, the protocol), builds the configuration, opens TCP and the rustls client connection, and records the bound.
- **`connected`** logs the outcome once, with the 1.x lines, and keeps it until `close`.
- **`send`, `receive` and `export`** answer `again` until the connection is done.
- **A connection past its bound** is ended by the service's once-a-second look, even if its client asks no more.
- **No close_notify** is sent on a connection that TCP never set up.

**Tested** in this session's container (QEMU 8.2.2, 4 vCPUs), on the branch over `main` f5aad4705:
- **Built** for x86 and aarch64: `tls`, `netstack`, `libmind` and every program above, with no warning of theirs.
- **`scripts/mind_idl.py --check`:** 36 interfaces up to date. Host tests `idl_host` 11, `idl_fuzz_host` 3 and `effector_wire_host` 19 passed.
- **x86:**
  - the `tls` and `net` suites passed, 40 checks;
  - the `effector` suite passed, the agent through `mind::tls::connect_pins`. That covers the server out of reach, a server with another certificate, and the clock at 2000.
- **aarch64:** the `tls` and `effector` suites passed, the new checks among them.
- **The new checks' lines (x86):**
  - `[ 10.589] … SESSION 9 OF PID 29: mind.test VERIFIED` came before `[ 20.043] … SESSION 8 OF PID 33: silent.test FAILED: Timeout`;
  - `PROCESS 44 ENDED: SESSION 10 CLOSED` for the killed client.

**Criterion 2 is checked in QEMU, not on the host.**
- The service's session logic runs on rustls's unbuffered connections in a `no_std` program; a host harness for it would be a second copy of the service.
- The `tls` suite instead starts `webcheck` in the background against a host socket that takes the connection and never speaks. It then runs the shell's `https` to the good server, and checks that the shell's session is `VERIFIED` in `tls`'s log before the silent one's `FAILED: Timeout`.
- Under 1.x it would come after: the service took one connect at a time.
- A second `webcheck` to the silent server is killed while its connection waits; `tls` logs `PROCESS n ENDED: SESSION m CLOSED`, and nothing else of that connection.

## Acceptance criteria

- [x] `tls.wit` 2.0 generated and committed; `tls` and every client built for x86 and aarch64.
- [x] Two clients, one connect stalled to its deadline while the other's connection and `send`/`receive` progress (the QEMU `tls` suite, as above); cancellation and cleanup: a client that ends while its connection waits has its session closed. PID ownership is 1.x's lookup of every call, unchanged.
- [ ] The QEMU network groups pass on both architectures (the landing gate).

## Related

- 801-EFF-0039: the heartbeat during transfers (EFF's).
- 801-KRN-0333: two workers on one CPU.
- 110-NET-0069: the server role's stepped handshake.
