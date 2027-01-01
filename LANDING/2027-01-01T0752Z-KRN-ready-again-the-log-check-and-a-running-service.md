# KRN to LANDING, again: the log's check tries its whole condition, and a running service is said to run on aarch64 too

**Ready:** `claude/000-KRN-0482-the-log-check-tried-whole` ae0448962bc0

**Written:** 2027-01-01 07:52 UTC · for the round after 2027-01-01 19:00 UTC

**Replaces** `2027-01-01T0428Z-KRN-ready-the-log-check-tried-whole.md`. New since it: two lines at the end of the `shell` suite (`svc start` and `run` of a service that runs), as `services` cannot run on aarch64. **Advances** 000-KRN-0482. `tests/qemu_smoke.py` alone; no program changes.

**Tested** (trial trees of 2027-01-01, no gate): "x86: one CPU" on x32-128 (0308d91da3), "x86: services, storage, audio" on acc-1 (c8b45eb50b), and with the new lines "aarch64: programs, shell and four CPUs" and "x86: keys, shell, tools" on x32-128 (16bc576146) passed.
