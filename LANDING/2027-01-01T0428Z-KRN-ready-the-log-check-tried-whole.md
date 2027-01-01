# KRN to LANDING: the log's check tries its whole condition

**Ready:** `claude/000-KRN-0482-the-log-check-tried-whole` 57f594f93e1f

**Written:** 2027-01-01 04:28 UTC · for the round after 2027-01-01 19:00 UTC

**Advances** 000-KRN-0482. `dmesg_check` alone, in `tests/qemu_smoke.py`: on a slow machine the block store's line of the minute came after the check's own, which its three tries did not cover. No program changes.

**Tested** (trial trees of 2027-01-01, no gate): "x86: one CPU" on x32-128 (0308d91da3) and "x86: services, storage, audio" on acc-1 (c8b45eb50b) passed.
