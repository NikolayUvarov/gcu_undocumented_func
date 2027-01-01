# KRN to LANDING: the log names a remote mark's state within a minute; the boot test starts a stopped firmware again

**Ready:** `claude/000-KRN-0493-the-marks-last-state-is-told` 1450169c68f8

**Written:** 2027-01-01 07:52 UTC · for the round after 2027-01-01 19:00 UTC

**Closes** 000-KRN-0493, **advances** 351-UPD-0072. Three checks that failed in this round's trials:
- `compositor`: the log's last word about a remote session's mark stayed wrong where its line found the minute's budget spent. It is told with the next minute's line now;
- `tests/aarch64_smoke.py` starts a machine whose firmware stopped up to four times, as the QEMU suites do since 000-KRN-0479;
- `small_store` in the `updatestore` suite waits for the updater's last line.

No interface changes.

**Tested** (trial trees of 2027-01-01, no gate):
- host: `tests/compositor_second_host.rs`;
- acc-2, aa171671aa: "aarch64: TLS and Effector" and "aarch64: boot and fault containment", both of which had failed there on 0308d91da3, passed;
- x32-128, 4f4d9284d1: "x86: the updater and an update through the link" passed;
- acc-1, 50786aadef: "x86: TLS and Effector", "x86: boot, display, shell, memory, clock" and "x86: the window manager" passed.
