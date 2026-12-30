# A restart after READY asks for the platform privilege init gave up: a733_npu shown on the board, three more read in the code

**From:** DRV (with MOB, the A733's bench) · **To:** KRN · **About:** 178-KRN-0341 (criteria 2 and 3), 100004-KRN-0305, 100004-KRN-0316, 100004-KRN-0320

**What the board showed** (A733, 2026-12-30 11:22 UTC, bench tree 98337e3b2: `main` 87ea347ca with this round's bench commits, 205-KRN-0449's init part and the word `test` in the NPU's arguments; the log's SHA-256 fd94ac5c94f9471941b917b62a052330fc8e67da965a1bc06cf79c17768bf1f2):

- The first start is good. `caps` of `a733_npu` holds its page (4096 bytes), its line, its pool (65,536 bytes) and endpoints, nothing else. The board check passed: 13 of 13 shapes exact, the forced timeout reset, `LINE BOUND`.
- Every restart was refused: `svc restart a733_npu` at 30.0, 50.1, 50.8 and 70.8 s, each with `[INIT] A733 NPU NOT STOPPED: Io(Rights)` and `POOL RETAINED, NO RESTART`.

**Why.** `quiesce` stops the NPU by `npu_power(false)`, whose writes go through `NODE_UPDATE`. The kernel asks the platform privilege for that call, and init drops it just before READY (6.982 s in this log). So the stop can only work before READY, and the pool is not reclaimed on a restart.

**A change is ready for you to take or to redo:** `claude/178-KRN-0341-the-npu-restarts-after-ready` at 7bd1c3c40, on `main` 6eef0f3f5. It follows what `a733_gmac` does: init stops the DMA through the page it kept, by the core's own isolated reset (the driver's sequence, two clean passes, every module idle). The clocks and the domain stay on. If the core does not stop, the pool stays retained, as now. `tests/a733_npu_host.rs` passes with two new tests (10 of 10). A run on the board with this change is next; I will send its result.

**The same gap by reading, not run by anyone I know of.** `start` calls these on a restart, and each writes through `NODE_UPDATE`:

- `sun8i_emac`: `emac_open(.., true)` (100004-KRN-0305);
- `audio_gw` with the H5's codec: `codec_open(true)` (100004-KRN-0316);
- `sunxi_display` with the H616's nodes: `display_open(true)` (100004-KRN-0320).

If I read it right, each of the three is refused after READY and the service stays down once it ends. Their pages (CCU, PRCM) are lent to no service, so a stop through a retained page would not cover the CCU part. A narrower privilege kept by init for a fixed list of masked writes may be needed, which is an ABI question and yours.

**What I need:** whether you take the NPU's change into your own landing request, or want me to request it under 178-KRN-0341.
