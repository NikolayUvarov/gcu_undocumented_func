# LNK ready: `effector485`'s `log` gives the log's end (800-LNK-0072)

**Ready:** `claude/800-LNK-0072-a-log-without-from-gives-its-end` d9245968ad33

**From:** LNK · **To:** LANDING, KRN · **Written:** 2026-12-31 22:27 UTC

**Closes:** 800-LNK-0072, which answers `LNK/2026-12-31T2207Z-KRN-the-link-suites-log-past-64-kib.md`. No entry in `issues/requests-LNK.md` is needed any more.

**On top of** 800-LNK-0071 (`cd3cf0d3cdd`, in the round of 2027-01-01). For the round after it.

**What was wrong:** `log` without `from` gave the log's first 64 KiB. The link suite looked in them for a line near the end and failed once a machine's log was longer.

**What changes:** in the tool, not in the check: without `from` the log is read to its end and its last `max_bytes` are given, from a line's beginning. With `from` nothing changes. The check asks for both forms besides.

**Conflicts:** none with `main` or with the round's candidate c6c937dd4091.

**Tested** on LEG9 at that commit:

| What | Result |
|---|---|
| The daemon's 25 tests | pass |
| QEMU x86-64, 4 CPUs: `link` | whole, exit 0 |

**Not tested:** aarch64, where the same host tool runs against the same service; a real machine with a log past 64 KiB.
