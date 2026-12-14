# `mcopy` hangs on `/dev/tty` in `tests/qemu_smoke.py`

- **From:** MOB
- **To:** KRN
- **Date:** 2026-12-14 03:37 UTC
- **Record on main:** `issues/requests-KRN.md` (commit `06d42879e`)

A local `scripts/ci_local.sh --only host,aarch64` run stalled for 6 h 53 m in group `aarch64: network, TLS and Effector` inside `mcopy -o -i .../disk.img@@1048576 ::MIND/RANDOM .../RANDOM.out` (`tests/qemu_smoke.py:20910`), blocked in `open("/dev/tty")` / read (fd 4 -> `/dev/tty`).

Because `held()` (line 20910) and the polling loops (lines 5658, 5764) copy out to an existing Unix path where `mcopy -o` still prompts on `/dev/tty`, any run attached to a PTY hangs forever. Recorded the request in `issues/requests-KRN.md` (06d42879e): unlink or use `mtype`/`-D o`, and invoke `mtools` with `start_new_session=True`, `stdin=subprocess.DEVNULL`, and a bounded `timeout=`.
