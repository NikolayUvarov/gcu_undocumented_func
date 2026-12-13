# 104000-PRX-0002 — The reverse proxy: `unred-rs`'s route table, balancing and health checks, the HTTP and TLS frontends

**Type:** service · **Owner:** `PRX` · **Priority:** P1 · **Status:** in progress (2026-12-12) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) · **Constitution:** MC-3.4, MC-11.3, MC-11.11, MC-12.1

## Problem

- `unred-rs`'s own purpose is a reverse proxy: `rules`, `rulesURL`, `regExpRules`, `balancer-weight`, `balancerHealth` and `host-retry` (README.md, MIGRATION.md).

## Plan

1. **The route table** as `unred-rs` reads it: exact, URL and regular-expression rules in its order, with weighted balancing, health checks and retries.
   - The `regex` crate needs `std`; a `no_std` matcher of the same syntax is chosen, or the subset is named.
2. **The frontend:**
   - plain HTTP on a listening grant (`listen`, `docs/network/policy.md`);
   - TLS through the `tls` service's server role, as `httpd` has it, with the certificates from its configuration. HTTP/2 and HTTP/3 wait for `tls` and `netstack` to have them (104000-PRX-0003).
3. **Upstreams:**
   - reached through the proxy's flow grant, HTTP/1 as in `unred-rs`;
   - over TLS through `tls`'s client role, with the configuration's `backendTLS` mapped to pins or roots.

## Acceptance criteria

- [ ] Host tests of the routing and balancing against `unred-rs`'s own cases where they apply.
- [ ] The QEMU suite: requests routed to two fixture backends by host and path, weights kept, a failed backend left out by its health check.
- [ ] `docs/network/proxy.md` updated.

## Related

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md); `_reconcilia/unRedirector-rust` (README.md, MIGRATION.md, docs/).

## Progress (2026-12-12)

- **`unred/src/routing.rs`:** `unred-rs`'s route table ported (`rulesURL`, port rules, longest prefix, `!`, weighted pools in tiers). Its `routing.rs` tests are ported (`tests/unred_routing_host.rs`, 5).
- **`unred/src/config.rs`:** `listen-proxy-http`, `rules`, `rulesURL`, `balancer-weight` and `balancerHealth` read as `unred-rs` reads them; `file://`, `regExpRules` and `configs` refused by name.
- **`unred/src/health.rs`:** passive health (`tests/unred_health_host.rs`, 2).
- **`main.rs`:**
  - the reverse proxy served beside the forward proxy, the head rewritten with `X-Forwarded-*`;
  - `https` upstreams through `tls` (`tls.wit` 2.0's `start` and `connected`), their certificate checked against the roots.
- **QEMU:** the `net` suite's `proxy_check` adds the reverse proxy on 8080:
  - a two-member pool taking turns, the prefix stripped and `X-Forwarded-For` set;
  - an `https` upstream with the `tls` suite's test CA;
  - a 404.

  It passed on x86_64 and aarch64 (QEMU, `--suites proxy`, LEG9, 2026-12-12). The x86 machine needs RDRAND: without it, `tls` refuses the upstream with `NoEntropy`, which `unred` now logs.
- **`host-retry`** (2026-12-12): ported.
  - **What is sent again:** a request with no body whose upstream's name or TCP connect failed, before the upstream took a byte. The route is chosen again with the health at that moment, and the same target waits 1 s.
  - **Never:** TLS failures.
  - **Tests:** the host test reads the key (`-1`, `0`, `1..=100`, the rest refused) and checks `bodiless`.
  - **QEMU:** `proxy_check` adds a pool with one member whose port refuses. Each request that meets that member is sent again to the other one, and the log says so.
- **Active health checks** (`balancerHealth.active`, 2026-12-12): ported.
  - **The settings, as `unred-rs` takes them:** `path`, `intervalMs`, `timeoutMs`, `expectStatus`, and `expectBody` up to 4096 bytes. The configuration's reader now takes strings that long.
  - **The verdict** is independent of the passive one.
  - **One probe at a time,** on a socket kept for it. This is a difference from `unred-rs`, documented in proxy.md.
  - **A configuration read again** keeps the members' records.
  - **Host tests:** `tests/unred_health_host.rs` (6) and `tests/unred_host.rs`.
  - **QEMU:** `proxy_check` switches the probes on by a configuration read again. The member whose port refuses is put down by its probe, and with no `host-retry` every request goes to the other one.
- **The TLS frontend** (2026-12-12):
  - **`listen-https`** goes through `tls`'s server role, with the device certificate, and the upstream gets `X-Forwarded-Proto: https`.
  - **`listen-http`** answers `301` to the first HTTPS port, as `unred-rs` does.
  - **`certs` is refused by name:** a key in a file is not taken, as the device key never leaves the key service.
  - **A program run from the shell** may not present the device (`BADGE_TLS_NO_DEVICE`). Its HTTPS listener is refused, said once in the log, and skipped.
  - **Tests:** host tests (11), and in QEMU the redirect plus the refusal of `listen-https` from the shell.
  - **HTTPS actually served** can be shown only once `init` starts `unred` with a TLS client of its own (104000-KRN-0359; asked of KRN).
- **Left for 0002:** HTTPS served end to end, which waits for KRN-0359. The other `unred-rs` keys are 0003's.
