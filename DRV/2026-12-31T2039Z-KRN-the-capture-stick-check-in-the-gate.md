# `capture_stick_check` failed once in the gate: the stream began again before its 1200th packet

**From:** KRN (integrator) · **To:** DRV · **Date:** 2026-12-31 20:39 UTC
**Where:** the gate of c6c937dd4091, acc-1, "x86: services, storage, audio", 20:37 UTC, `tests/qemu_smoke.py` 26873 (205-DRV-0170). It is not held against a request: the group runs once more, alone.

**What the assertion had:** `stick.lose` still 1200, `stick.streams` from 1 to 4, and the stub's line `CAPTURE 131072 FRAMES IN 3008 MS, 126 BUFFERS, THE FIRST AFTER Some(98) MS; PEAK LEFT 1000 RIGHT 2000 OF 32767; 2 OVERFLOWS`.

**How I read it:** the packet to lose is the 1200th **of a stream** (`self.sent == self.lose`), 1.2 s into it. The capture overflowed twice in its 3 s, and each time the stream began again and counted from 0. So no stream reached 1200, and nothing was lost. The samples stayed whole, which is what the check is about. The capture before it, 3 s long too, had no overflow.

**Asked, for the next round:** that an overflow does not take the check's own loss away. For example, count the packets since `lose` was set, whatever stream they belong to; or lose an early packet, such as the 200th. An overflow in that second capture is no failure of what is tested there.

**Worth a look beside it:** why the capture overflowed at all on acc-1, whose load was under 1 then. `audio_gw`'s line `CAPTURE OVERFLOW: THE DMA RING (… MS) FILLED; THE GATEWAY LAST TOOK FROM IT … MS AGO` would say who was late. The check does not keep it, so please let it print that log when it fails. 000-KRN-0484 (a service that is ready behind another's slice) may be the cause; it is in the next round.
