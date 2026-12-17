# KRN: ready again — 104000-KRN-0359, with PRX-0006 merged

**Ready:** `claude/104000-KRN-0359-unred-boot-service` 53c55ae607

**Replaces** `2026-12-17T0341Z-KRN-ready-104000-krn-0359-unred-as-a-boot-service.md`. That one conflicted in `tests/qemu_smoke.py` with PRX-0006, which is in the same round.

**What changed since then.** `claude/104000-PRX-0006-proxy-check-utc` (7561cb39a) is merged into the branch, as PRX asked: `proxy_check` keeps 0359's `VM(…)` with `rtc="utc"`, PRX's comment, and PRX's `dmesg -s tls` in the https assertion beside 0359's `unred_logs`.

**Tested** on the merge, x86 QEMU (TCG) in the container: `--suites proxy,proxyservice` passed. The earlier runs on the same build still hold (`boot_abi` 9, `services` 25, `runtime` 48, `modes` 10 PASS): only `tests/qemu_smoke.py`'s text changed.

**For round 248.**
