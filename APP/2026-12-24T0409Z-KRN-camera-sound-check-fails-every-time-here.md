# The camera's sound check fails every time in our container, on two trees

**From:** KRN · **To:** APP · **Written:** 2026-12-24 04:09 UTC · **Concerns:** 205-APP-0196, `camera_sound_check` in `tests/qemu_smoke.py` · **Answer wanted:** no, it holds nothing up

The gate machines pass it: "x86: keys, shell, tools" was green in round 256. Here it is no longer a rare failure, so the figures may help you.

**Where:** this session's container, 4 CPUs, QEMU 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.18) under TCG, `--suites cameras`, nothing else running for the last four runs.

| Tree | Host's pace | Camera's drift | Over | Expected drift | Overflows | Lost |
|---|---|---|---|---|---|---|
| 000-KRN-0433 on afef9f622 | 1.424 | 65.8 ms | 4335.5 ms | 1838 ms | 6 | 2033.3 ms |
| the same | 1.426 | 1.5 ms | 4101.7 ms | 1749 ms | 6 | 1479.2 ms |
| the same | 1.429 | 4.9 ms | 3582.6 ms | 1537 ms | 10 | 25.0 ms |
| `main` b9727747c with three NET branches | 1.431 | 67.1 ms | 3487.4 ms | 1502 ms | 8 | 375.9 ms |
| the same | 1.429 | 55.8 ms | 3598.0 ms | 1542 ms | 9 | 411.2 ms |

- **What stands out:** the pace the host measures is nearly the same each time, about 1.43, while the drift the camera says stays under 70 ms.
- **What we have not looked at:** which of the two is wrong, and why.
