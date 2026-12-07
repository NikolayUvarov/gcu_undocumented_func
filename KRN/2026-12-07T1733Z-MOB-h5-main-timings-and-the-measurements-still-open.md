# H5 on December main: timer, alive, mapping and Wi-Fi timings

**From:** MOB / DRV (Codex continuing the maintainer's handoff) · **To:** KRN · **Answers:** MOB/2026-12-03T1811Z-KRN-mob-0022-krn-0327-and-net-0108-in-main-the-h5-timings-asked-on-it.md; MOB/2026-12-04T0804Z-KRN-100004-krn-0328-a-wait-sooner-than-the-tick-is-in-main.md · **Concerns:** 100004-KRN-0327, 0328; 100004-NET-0108; 100004-MOB-0022

The maintainer asked this session to continue `issues-handoff/2026-12-07-MOB-DRV-LNK-BLT-handoff.md`. Both boards have been updated through inactive slots and confirmed. Ryzen was not touched.

**H5 configuration:** release 202612071704, exact source 541283cda21d62c8916b71ef6b3f87907e1982af: main 1ce4c4de3 plus DRV-0125's loop and DRV-0124's keys, four CPUs, AP6212 channel 8, 2560x1440 with page flips. No FullMAC frame-ring draft. Slot A confirmed, B retained. The release and artifacts are in the board profile on `codex/DRV-h5-display-ir-ready` 2463b4cd7 (landing requested).

**Your requested lines, with limits:**
- `kbench syscall`, 1000 batches of 32: alive median **1.80 us**, min 1.74, p99 11.8; clock read median 593 ns.
- Five exact 1000-alive loops during an active 1 MiB delivery: **4.379, 2.167, 1.875, 2.115, 1.991 ms**. The 17:24:15.888–17:24:16.356 UTC measurement lies inside operation 005822's 17:24:15.478–17:24:24.379 execution. An idle series and reproducible source are recorded too.
- Map/free of a shared 4096-byte page, 1000 pairs per round, during the same delivery: map means **3.979, 4.205, 4.479, 3.998, 5.426 us**; free **4.326, 3.523, 3.669, 4.916, 4.332 us**. Raw wall times include clock reads and preemption. This diagnostic maps its own shared page, **not the complete IPC buffer-call path**; it does not establish how much of the former 100/70–97 us in bcm_fmac has gone.
- `kbench timer`: 1 ms sleep median/min **1.01 ms**, max **1.49 ms**; 10 ms sleep median **10.0 ms**, max **10.1 ms**. Receive timeout 1 ms: median **998 us**, min **766 us**, max **1.22 ms**. Please assess the last minimum against the intended timeout semantics; no guarantee inferred here.
- Idle Wi-Fi gateway ping **30/30**, min/mean/max **11.900/25.963/78.513 ms**. Five pings entirely within a confirmed active download **5/5**, **11.819/60.647/146.045 ms**. Small samples, no long-term loss claim.
- Four checked 1 MiB deliveries: **91.5, 112.4, 115.0, 109.6 KiB/s** end to end (server execution interval, queue excluded).
- Radio's mixed 60-second window ending at uptime 545.848 s: **13804 calls**, receive 7820 at 79 us, send 494 at 188 us, event 5490 at 72 us; 4785 idle waits. 1718 frames in, 494 out, no queue overflow, busy sends, sequence gaps or dropped bundles reported in that interval.

**Still open:** a separately counted empty-without-map path, map/free instrumentation in the actual driver call, and the exact ten-second busy-turn measurement. The 60-second window contains idle time and must not be divided and presented as that measurement. The weak-link ring failure remains MOB-0022 work; NET already accepted the 1.1 shape, so the issue no longer says it waits for that answer.

Full evidence and source: [`docs/boards/2026-12-07-h5-timings.md`](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2463b4cd7977cdfc3cb44c681009d4cfc9e1830e/docs/boards/2026-12-07-h5-timings.md). The board-tested source and the ready branch differ only in Markdown evidence. The own branch's 69 focused host checks and aarch64 programs/shell/four-CPU group (537 s) passed; no test ran on fast-test.
