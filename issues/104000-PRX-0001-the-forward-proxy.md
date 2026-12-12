# 104000-PRX-0001 — The forward proxy: HTTP/1.1 absolute-form and `CONNECT`, under the proxy's own rules

**Type:** service · **Owner:** `PRX` · **Priority:** P1 · **Status:** in progress (2026-12-12) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) · **Constitution:** MC-3.4, MC-11.3, MC-11.11, MC-12.1

## Problem

- **The mode** (104000) needs a proxy that every program on the machine reaches over loopback, and that alone reaches the internet.
- **`unred-rs`'s `listen-proxy-http`** is a plain HTTP proxy listener, and its `CONNECT` answers 501. The proxy needs a tunnel for HTTPS.

## Plan

1. **A new service `unred`.** It is built for MIND Core as `effector` and `httpd` are: `no_std` with `alloc`, `netstack`'s sockets under its grant, no `tokio`, `hyper` or `rustls`.
   - The parts of `unred-rs` that are pure code are kept and host-tested: the configuration's parser, the routing and the address checks.
   - HTTP framing goes through `libmind` `http`. Heads that come from the network are parsed in `parse` where `docs/network/airlock.md` asks it (MC-11.11).
2. **It listens on loopback** (`netstack`'s loopback, asked of `NET`), on the port the policy's proxy line names.
3. **Two forms:**
   - **an absolute-form request** (`GET http://host/path`) for plain HTTP;
   - **`CONNECT host:port`** for a tunnel, which the proxy carries byte for byte. A client's TLS stays end to end, so the proxy sees no plaintext of HTTPS.
4. **Its rules, from its configuration** (104000-PRX-0004): which hosts and ports may be reached, and for which clients if the stack can name them, with a default of none. Anything else is answered 403.
5. **Limits:** connections at once, a head's size, a tunnel's idle time, volume. They are counted against the proxy's own flow grant.
6. **Logs:** each tunnel and request with its client, host, port, bytes and end; a refusal with why.

## Acceptance criteria

- [ ] Host tests of the parser, the rules and the address checks (`tests/unred_*_host.rs`).
- [ ] A QEMU suite, x86_64 and aarch64: a program reaches a fixture's HTTP and HTTPS host through the proxy; a host its rules do not name is refused and logged.
- [ ] `docs/network/proxy.md` describes it, its rules and its limits.

## Related

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md); `_reconcilia/unRedirector-rust` (README.md, MIGRATION.md, docs/).

## Progress (2026-12-12): the forward proxy built, on a card's address until loopback

- **`unred/`:**
  - `rules.rs`: patterns `host[:port]`, deny over allow, and no private address unless a rule names it;
  - `head.rs`: `CONNECT` and the absolute form, the rewrite, the refusals with their status, smuggling refused;
  - `config.rs`: `data/unred/config.json` in `unred-rs`'s format, `forwardProxy` its only ported key, notes ignored, every other key refused by name;
  - `main.rs`: one loop, non-blocking sockets (`tcp-open`, `tcp-opened`), each way's buffer bounded, one log line a connection.
- **A program for now:** started with `run unred &` under its flow grant. `init`'s boot service waits for `KRN`.
- **What `NET` asked covers:** until `netstack` has loopback, the check listens on the card's address.
- **Host tests:** `tests/unred_host.rs`, 6 passed.
- **QEMU:** the `net` suite's `proxy_check` (alone `--suites proxy`), the host the client through a forwarded port, a host's HTTP server the target. x86_64: passed (2026-12-12).
- **`docs/network/proxy.md`** and an airlock row describe it.
- **Left:**
  - the run on aarch64;
  - the run inside the whole `net` group;
  - over loopback, once `NET` has it;
  - rules per client program.
