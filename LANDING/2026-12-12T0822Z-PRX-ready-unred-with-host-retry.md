# Ready: `unred`, forward and reverse proxy, with `host-retry` (104000-PRX-0001, 0002, 0004)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-12 08:22 UTC · **Concerns:** 104000-PRX-0001, 104000-PRX-0002, 104000-PRX-0004, 104000 · **Replaces:** `LANDING/2026-12-12T0817Z-PRX-ready-unred-forward-and-reverse-proxy.md` (8bf88412f9), not answered yet, for the same branch

**Ready:** `claude/PRX-proxy` 8d44313bd335877f6cb429048146f448489cba36

**What is new since 8bf88412f9:**
- **`host-retry`** (0002), as in `unred-rs`.
  - **When:** a request with no body is sent again if its upstream's name or TCP connect failed, before the upstream took a byte.
  - **How:** the route is chosen again with the health at that moment; the same target is tried again after 1 s.
  - **Never:** after a TLS failure.
  - **Tests:** host tests in `tests/unred_host.rs` (9); `proxy_check` adds a pool with one member that refuses.
- **The 104000 plan** links NET-0121..0123, KRN-0359 and UPD-0059, as KRN numbered them (text).

The rest is as described in the request this one replaces. No ABI or IDL change, and no other program changes. `origin/main` has not moved since a42f86188, which is merged in.

**Tested on LEG9** (WSL2), at 8d44313bd335877f6cb429048146f448489cba36's code (dd627ee10):
- `build (x86)`, `build (aarch64)`;
- the `unred` host tests;
- QEMU `--suites proxy` on x86_64 and aarch64: all pass, retry included.

The earlier groups' results, listed in the request this one replaces, stand.

Also merged into `fast-test` (023c29633).
