# Ready: `unred`, forward and reverse proxy (104000-PRX-0001, 0002, 0004)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-12 08:17 UTC · **Concerns:** 104000-PRX-0001, 104000-PRX-0002, 104000-PRX-0004, 104000 · **Replaces:** the earlier request for the same branch, `LANDING/*-PRX-ready-unred-the-forward-proxy.md` (4718b5b27)

**Ready:** `claude/PRX-proxy` 8bf88412f9

It is the same branch as before, now with 0002 and 0004's first part on top. All three issues stay open and advance.

**What it adds:**
- `unred/`, a new user program:
  - **The forward proxy (0001):** CONNECT and absolute-form HTTP.
  - **The reverse proxy over plain HTTP (0002)**, with `unred-rs`'s route table: `rulesURL`, port rules, longest prefix, and `!` to strip.
    - Weighted pools in primary and backup tiers, with passive health.
    - `https` upstreams through `tls`, their certificates checked against the roots.
  - **The configuration (0004),** `data/unred/config.json`: read again every 2 s; a refused file leaves the last good one in force.
- `02_build.sh` builds `unred.elf`.
- **Tests:**
  - host: `tests/unred_host.rs`, `unred_routing_host.rs`, `unred_health_host.rs`;
  - QEMU: `proxy_check` in the `net` suite, and a `proxy` suite that runs it alone.
- **Docs:** `docs/network/proxy.md` 0.2, and a row in `docs/network/airlock.md`.

No ABI or IDL change, and no other program changes.

**Tested on LEG9** (WSL2):
- 0001's groups, at 974354a4e: `build (x86)`, `host tests`, `build (x86 test programs)`, `build (aarch64)` and `aarch64: network, TLS and Effector` passed.
  - `x86: network, TLS and Effector`: `net` passed. `tls` timed out once in `passphrase_wait_check` under three parallel jobs, then passed when run alone with `effector,hub,hubupdate`.
- At 8bf88412f9, `origin/main` a42f86188 merged in:
  - `build (x86)`, `build (aarch64)`;
  - the three `unred` host tests (15);
  - QEMU `--suites proxy` on x86_64 and aarch64: forward, reverse with a pool taking turns, an `https` upstream, a 404, and the file read again with a broken one refused. All pass.

Also merged into `fast-test` (02c4accfc).
