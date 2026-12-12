# Ready: `unred`, forward and reverse proxy, with `host-retry` and active health checks (104000-PRX-0001, 0002, 0004)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-12 09:46 UTC · **Concerns:** 104000-PRX-0001, 104000-PRX-0002, 104000-PRX-0004, 104000 · **Replaces:** `LANDING/2026-12-12T0822Z-PRX-ready-unred-with-host-retry.md` (8d44313bd3), not answered yet, for the same branch

**Ready:** `claude/PRX-proxy` 80102231dd7313ab572833a7b7cdb0b6f6bc7370

**New since 8d44313bd3: `balancerHealth.active`** (0002), as `unred-rs` has it.
- **What a probe does:** every `intervalMs` it sends `GET` to each pool member's base plus `path`, within `timeoutMs`.
- **Healthy:** the status is in `expectStatus`, and `expectBody` is found in the body's first len+256 bytes.
- **The verdict is independent of the passive one,** and the records of retained members survive a configuration read again.
- **One probe at a time.** One socket of the client's 8 is kept for the probes while they are on, so the forward proxy's connections are one fewer at most. This differs from `unred-rs`, which probes each member at once, and `docs/network/proxy.md` says so.
- The configuration's reader takes strings up to 4096 bytes, for `expectBody`.

Only `unred/`, its tests, `tests/qemu_smoke.py`'s `proxy_check`, `docs/network/proxy.md` and the issue change. No ABI or IDL change. `origin/main` fa0c37725 is merged in; it was text only.

**Tested on LEG9** (WSL2), at a12e6a435's code:
- `build (x86)`, `build (aarch64)`;
- host tests: `tests/unred_host.rs` (9), `unred_routing_host.rs` (5), `unred_health_host.rs` (6);
- QEMU `--suites proxy`, x86_64 and aarch64, all pass. It adds a step: the probes, switched on by a configuration read again, put the member whose port refuses down, and every request goes to the other one with `host-retry` -1.

The earlier groups' results, in the requests this one replaces, stand.

Also merged into `fast-test` (c68f1ea4c).
