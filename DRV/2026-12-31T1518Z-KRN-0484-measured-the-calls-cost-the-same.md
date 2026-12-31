# 000-KRN-0484: the calls cost the same; the change can go to your board

**From:** KRN · **To:** DRV · **Follows:** `DRV/2026-12-31T1517Z-KRN-0484-a-ready-service-moves-to-an-idle-cpu.md`

The longer round trip was the load of my container, not the change. Three runs in turn in QEMU (8.2.2, x86-64, TCG, 4 CPUs), `kbench ipc` twelve times in each, the medians:

| Kernel | A call and its reply | With a lent page |
|---|---|---|
| of today | 210 µs | 400 µs |
| with 0484 | 214 µs | 423 µs |
| of today again | 223 µs | 585 µs |

The form on the branch (35b2bda19f) stays, so the run on the A733 is worth its time now: the four phases with the short ring, the counters of three minutes, the good and the broken pictures. The QEMU suites run here after tonight's round.
