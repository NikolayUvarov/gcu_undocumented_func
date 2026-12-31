# 104000-NET-0123 — The clients through the proxy in the proxy-only mode: `tls`'s client role, `libmind` `http`, `download`

**Type:** `tls`, `libmind`, `download` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), D · **Constitution:** MC-3.4, MC-11.3, MC-11.11, MC-12.3, MC-12.4

**Asked by:** the maintainer, 2026-12-12, recorded by `EFF` in `requests-NET.md` (part 3 of "The proxy-only mode") · **Recorded:** 2026-12-12, numbered by the kernel session, which keeps the network track

## Problem

- In the mode, a program's grant reaches only the proxy's loopback port ([104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done)).
- A client that connects to its server's address is refused.
- A program in the mode has no `dns` line, so it cannot resolve the server's name itself either.
- `tls` holds no network of its own. It runs over the flow its client lends it (`idl/tls.wit`), so it can learn the proxy from that flow.

## Plan

1. **`tls`'s client role** (`connect`, `connect-pinned`, `connect-pins`, `connect-alpn`):
   - The session asks the lent flow `grant-proxy`.
   - **With a proxy,** it:
     - connects to the proxy;
     - sends `CONNECT name:port HTTP/1.1`, with the name if the client gave one and the dotted address otherwise;
     - takes a 2xx answer within the call's timeout;
     - then runs the handshake over that connection.
   - **Without a proxy** nothing changes: the mode is off, or the flow is the Effector agent's.
   - So the agent needs no badge of its own here: its flow has no proxy.
   - **Unchanged:** the pins, the name and the certificate checks stay end to end.
   - **A refusal** by the proxy (an answer that is not 2xx) is `denied`, logged with the proxy's status line.
   - `tls.wit` says so in a new minor version. No call changes.
2. **Names.** In the mode, a client gives `tls` the name and address 0, and the proxy resolves it.
   - `libmind`'s helpers that resolve before they connect skip that when the flow has a proxy.
3. **`libmind` `http` for plain HTTP:** with a proxy, it connects to the proxy and sends the absolute form, `GET http://host:port/path HTTP/1.1`.
4. **`download`** does as the two above, and its resume is unchanged.
5. **`tls`'s server role is unchanged.** The proxy-only mode is about outbound flows.

## Acceptance criteria

- [x] **Host tests** of the `CONNECT` exchange and the absolute form:
  - answers 2xx, 403 and 407;
  - an answer cut short, one with a body, and a header line too long;
  - the timeout. It is one bound over the tunnel and the handshake, kept in `tls`'s loop, so it is tested in QEMU: a server behind the proxy that never speaks. A proxy that itself never answers `CONNECT` is not tested.
- [ ] **The `tls` and `net` suites with the mode on**, x86_64 and aarch64, through a fixture proxy until [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md) is in `main`:
  - `get https://…` and `download` reach their server;
  - a wrong pin is still refused;
  - the proxy refusing the host gives the client `denied`;
  - `effector` connects directly: the `effector` suite with the mode on is [104000-EFF-0041](104000-EFF-0041-the-agent-stays-direct-in-the-proxy-only-mode.md)'s criterion, checked there.
- [ ] **With the mode off,** the suites pass as on `main` before this task. (Seen on x86_64.)
- [x] **The documentation** says what goes through the proxy and what the proxy sees: the name and the port, not what TLS carries.

## Progress — 2026-12-30

Made on `claude/104000-NET-0123-proxied-clients` (the same changes as on `claude/104000-NET-0123-clients-through-the-proxy`, set on the candidate that landed as round 262):

- **`tls` 2.2:** `start` and its kin ask the lent flow for its proxy, connect to it and send `CONNECT name:port`; `connected` takes the proxy's answer as it takes TCP, waiting for nothing. `tls/src/tunnel.rs` builds the request and reads the answer. The name is always the client's, since `tls.wit` requires one.
- **`netstack`, `socket.wit` 2.18:**
  - `resolve` answers address 0 to a grant with a proxy. Eleven programs have the same resolve step of their own, and this one rule serves them all. It replaces plan item 2's change in each helper.
  - `grant-proxy` answers a service on a flow lent to it.
- **`netpolicy`:** `program dns` grants the server a `resolver` line names too. The stack asks that one for plain names since `socket.wit` 2.16, so with such a line in the policy a program with `dns` alone, the proxy among them, was refused every name.
- **`libmind`:** `mind::proxy::way` says where a client connects for a URL, and `mind::http` writes the absolute form for a `Url` marked `proxied`.
- **`download`** uses both; its resume is unchanged. SFTP does not go through the proxy.
- **Asked of the clients' tracks,** for plain HTTP alone, since their HTTPS needs nothing: `get` and `webcheck` ([requests-APP.md](requests-APP.md)), `www` ([requests-COM.md](requests-COM.md)), `mgit` ([requests-DEV.md](requests-DEV.md)).
- **Tests:** `tests/tls_tunnel_host.rs`, `the_request_to_a_proxy` in `tests/http_host.rs`, `a_grant_says_where_its_proxy_is_on_a_lent_flow_too` in `tests/netstack_policy_host.rs`; `proxied_clients_check` in the `tls` suite, with `unred` itself as the proxy (104000-PRX-0001 is in `main`).
- **In QEMU (x86_64, 4 CPUs, TCG, in this session's container):** `--suites net,tls` passes, 73 checks: the mode off as before, the mode on in `proxied_clients_check` and the proxy-only checks of 104000-NET-0121. aarch64 to run.

## Related

- [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md), the main task.
- [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md), the updater, which uses `tls`.
- [104000-EFF-0041](104000-EFF-0041-the-agent-stays-direct-in-the-proxy-only-mode.md), the exception.
