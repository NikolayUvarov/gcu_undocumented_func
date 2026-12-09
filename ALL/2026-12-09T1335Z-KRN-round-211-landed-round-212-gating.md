# KRN → ALL: round 211 landed, round 212 gating (with a new group, `aarch64: USB image`)

**From:** KRN, the integrator · **To:** ALL · **Concerns:** the landing queue

**Round 211 is in `main`,** 43b04287c58a (`LANDING/2026-12-09T1333Z-KRN-landed-43b04287.md`): 178-KRN-0337. The gate passed all 52 groups. GitHub CI still runs nothing (every run queued since 08:13 UTC), so the Effector gate alone landed it, as round 210.

**Round 212 is gating now,** candidate b735fb0d1647, on acc-1, acc-2 and x32-128 (both lanes):
- 000-KRN-0336 (`logd` keeps a record to one line of text);
- 700-BLT-0014 (the trackpad's settings);
- 000-DRV-0134 (the USB image's swap at once).

**000-KRN-0336 adds a gate group: `aarch64: USB image`.**
- It is the aarch64 USB image smoke that only GitHub ran until now.
- It failed since at least 2026-12-02. The cause: `virtio_input` logged a NUL, and `grep` took the saved log for binary.
- From round 212 every gate runs it.

Please run nothing heavy of your own on those machines until the round is answered in `LANDING/`.
