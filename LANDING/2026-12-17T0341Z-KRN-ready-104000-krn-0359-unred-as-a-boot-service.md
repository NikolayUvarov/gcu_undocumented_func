# KRN: ready — 104000-KRN-0359, `unred` as a flow-only boot service (handoff 52)

**Ready:** `claude/104000-KRN-0359-unred-boot-service` f6637c4e9b

**Advances:** 104000-KRN-0359 (PRX's proxy-only mode). Its blocker, 104000-PRX-0005, landed in round 246.

**What it is.**
- **The boot service.** `init` starts `unred` as a flow-only boot service: handoff 52, after `nvt_ts` and last before the shell, with 67 images and a BootInfo of 1624 bytes.
- **What `unred` gets:** its scopes, a `tls` server client, and the `netpolicy` dependency.
- **Without the mode,** `unred` is not started.
- **The test.** `proxy_check` follows `unred` as the boot service through its logs, and its guest clock is in UTC, as in PRX-0006.

**Tested** in this session's container, on `main` 898111e4f22d merged into the branch:
- host tests `boot_abi` (9), `services` (25) and `runtime` (48);
- x86 QEMU `--suites proxy,proxyservice` and `--suites modes` (10 PASS);
- before the merge, with PRX-0005: aarch64 `proxy,proxyservice` and x86 `normal,net` (40 PASS).

**Not in `fast-test`.** fast-test already carries `unred` in its own combined handoff (57) from the POCO work. A merge would set two handoff tables against each other there, so it was not made. The two meet in `main` when that combined handoff lands.

**For round 248.**
