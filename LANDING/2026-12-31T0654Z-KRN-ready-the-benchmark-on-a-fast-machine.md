# KRN to LANDING: the network benchmark's checks on a fast machine

**Ready:** `claude/000-NET-0140-the-benchmark-on-a-fast-machine` 4c18b287156c

Mends what stopped round 263's third gate: two checks of 000-NET-0140 took one machine's timing for a rule. Tests and one text only, `tests/qemu_smoke.py`; nothing in an image changes.

**Tested** (213ad3033cf8 = the round's candidate 3b10813e1f90 with this branch merged; QEMU, TCG, 2026-12-31): "x86: network benchmark" five times, on acc1 (twice), acc2 and both lanes of x32. The ten groups that gate did not reach passed on the same tree.

For round 263.
