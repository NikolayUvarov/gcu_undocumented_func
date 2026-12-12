# 104000-PRX-0003 — The rest of `unred-rs`, by its migration map: authorisation, limits, budget, operator endpoints and what is not ported

**Type:** service · **Owner:** `PRX` (open) · **Priority:** P1 · **Status:** open (2026-12-12) · **Blocked by:** — · **Main task:** [104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md) · **Constitution:** MC-3.4, MC-11.3, MC-11.11, MC-12.1

## Problem

- `unred-rs` has much besides routing: `fsAuth` and its authoriser, `rateLimit`, `abuse`, `trafficBudget` and `alerts`, `unRedAdmin` (`/unRed/*`), `cache`, WebSocket, WebDAV (`passthroughDAV`), `certExpiry` and OCSP, `selfUpdate`, `http3`, SST/RPC, image marks.

## Plan

1. **A table of every key and module of `unred-rs`,** in `docs/network/proxy.md`: ported, ported later, or not ported, and why. `unred-rs`'s own MIGRATION.md is the model.
2. **To port:** authorisation, rate limits, scanner protection, the traffic budget and alerts (to the log), the operator endpoints, WebSocket, the cache.
3. **Not as in `unred-rs`:**
   - `selfUpdate`: MIND's updater takes the service with the release;
   - `certbot` and ACME: decided with `NET`;
   - HTTP/2 and HTTP/3: after `tls` and `netstack` have them;
   - processes it starts (the managed authoriser): MIND has no `fork`, so another service or nothing.

## Acceptance criteria

- [ ] The table, with every key of `unred-rs`'s README and MIGRATION.md.
- [ ] Each ported part with its host tests, and its check in the QEMU suite.

## Related

[104000](104000-unredirector-on-mind-core-and-the-proxy-only-mode.md); `_reconcilia/unRedirector-rust` (README.md, MIGRATION.md, docs/).
