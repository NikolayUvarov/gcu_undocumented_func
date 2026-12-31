# 104000 — unRedirector on MIND Core, and a mode in which no program reaches the internet but through it

**Type:** main task · **Owner:** `PRX` · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** D (session parsers with minimal authority), G (user services) · **Constitution:** MC-3.4, MC-3.13, MC-11.3, MC-11.11, MC-12.1, MC-12.4

**Asked by:** the maintainer, 2026-12-12: port the tool `unRedirector-rust` (`unred-rs`, the Rust brother of `unRedirector`) to MIND Core, as the Effector agent was ported; and add a mode, set in configuration files, in which no program can go to the internet bypassing the proxy. The Effector agent is the exception to that rule.

## Problem

- **The tool.** `unred-rs` (`_reconcilia/unRedirector-rust`, about 21 600 lines of Rust; its base and contract are `_reconcilia/unRedirector`, Go) is an HTTP router and proxy:
  - a reverse proxy with a route table, weighted balancing and health checks, TLS termination, authorisation, rate limits, protection from scanners, a traffic budget, alerts, operator endpoints, WebSocket, WebDAV, a cache and SST/RPC through a two-way stream;
  - `listen-proxy-http`, a plain HTTP proxy listener (a Rust extension). `CONNECT` answers 501 there today.
- **It cannot run as it is.** It is built on `tokio`, `hyper`, `rustls`/`ring`, `quinn` and the host's files, processes and signals. On MIND Core a service has no POSIX layer:
  - it reaches the network through `netstack`'s sockets under a flow grant (`docs/network/policy.md`), and TLS through the `tls` service;
  - it gets its files from scopes `init` gives it.
- **Nothing makes a program use a proxy.** Any program with a flow grant reaches what its rules name, directly. A browsing grant (`browse`) reaches any public address.
- **No loopback.** `netstack` has none, so a program cannot reach a service on the same machine over TCP. A local proxy needs that.

## Plan

The parts, by track. Each track numbers its own; this task gathers them.

1. **`PRX`, the port** (this track, open):
   - [104000-PRX-0001](104000-PRX-0001-the-forward-proxy.md): the forward proxy that the mode needs first;
   - [104000-PRX-0002](104000-PRX-0002-the-reverse-proxy.md): the reverse proxy;
   - [104000-PRX-0003](104000-PRX-0003-the-rest-of-unred-rs.md): the rest of `unred-rs`, by its own migration map;
   - [104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md): its configuration files and its place as a boot service.
2. **`NET`** (numbered by KRN, 2026-12-12; order: 0122 and 0121, then 0123):
   - [104000-NET-0121](../issues-done/104000-NET-0121-the-proxy-only-mode-in-netpolicy.done): `netpolicy`'s proxy-only mode, the line `proxy-only PROGRAM tcp PORT`, `socket.wit` 2.14 `grant-proxy`;
   - [104000-NET-0122](../issues-done/104000-NET-0122-loopback-in-netstack.done): loopback in `netstack`, TCP between programs, under grants;
   - [104000-NET-0123](../issues-done/104000-NET-0123-clients-through-the-proxy.done): the clients (`tls`, `download`, `libmind` `http`) going through the proxy when the mode is on.
3. **`KRN`:** [104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done). `init` starts the proxy as a flow-only boot service, with its file scopes and its grant, and says why `timed` waits in the mode. It waits for PRX-0004 and NET-0121.
4. **`UPD`:** [104000-UPD-0059](../issues-done/104000-UPD-0059-the-updaters-fetches-through-the-proxy.done), the updater's fetches through the proxy in the mode; after NET-0123.
5. **`EFF`**: [104000-EFF-0041](104000-EFF-0041-the-agent-stays-direct-in-the-proxy-only-mode.md). The agent and its server stay direct in the mode, the one exception, and the `effector` suite shows it.
6. **`APP`** (asked in [requests-APP.md](requests-APP.md)): the shell shows the mode, and its tools that fetch keep working through the proxy.

**What the mode means,** to be settled in the `NET` request and its task:
- **Set in configuration files:** a line in `netpolicy.txt` (and `system/netpolicy/netpolicy.txt` as changed) names the proxy's program and its local port. The proxy's own rules are in its configuration (`data/unred/`).
- **While it is on:**
  - every outbound flow to an address that is not loopback is the proxy's alone;
  - any other program gets only the proxy's loopback port: no address rule, no `browse`, no `dns`, no run-time question past the proxy;
  - **the Effector agent** (`effector`, the session) keeps its flow to its pinned server, as now. It is the only exception: it is how the owner manages the machine, and it must not depend on the proxy (801 S5).
- **What it does not change:**
  - `netstack`'s own DHCP;
  - the proxy's own resolver;
  - listening grants (traffic coming in);
  - MIND Link over the cable, which is no network.
- **What the mode costs:**
  - `timed` (NTP over UDP) cannot go through an HTTP proxy, so it does not run in the mode; the clock comes from the Effector server's time (801-EFF-0040);
  - a program that cannot speak to a proxy loses the network.

## Acceptance criteria

- [ ] `PRX`'s four tasks done, with their host tests and the QEMU suite of the proxy, x86_64 and aarch64.
- [ ] In QEMU, with the mode on:
  - a program with an address rule and one with a browsing grant reach nothing directly, and are logged;
  - through the proxy they reach what its rules allow, and nothing else;
  - the Effector agent reaches its server directly;
  - the updater takes a release through the proxy.
- [ ] With the mode off, nothing changes against `main` before this task.
- [ ] `docs/network/policy.md` and `docs/profile` say what the mode guarantees, on which configurations it was tested, and what it does not cover.

## Related

`_reconcilia/unRedirector-rust` (README.md, MIGRATION.md, docs/), `_reconcilia/unRedirector`; [750](750-effector-agent.md) (the Effector agent, ported the same way); [docs/network/policy.md](../docs/network/policy.md); [801](801-the-bench-stays-manageable.md) (S5).
