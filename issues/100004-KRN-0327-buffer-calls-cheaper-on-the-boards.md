# 100004-KRN-0327 — Buffer calls cheaper on the boards: no TLB flush on a map, by address on an unmap, the reaper paced, no map for an empty answer

**Type:** kernel, `libmind` (`wire`) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 204; the H5's first timing recorded, the buffer call itself still to be timed) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for MOB's 100004-MOB-0022 · **Constitution:** MC-2.6, MC-2.11, MC-3.6, MC-12.2, MC-12.9

## Problem

MOB timed `bcm_fmac` on the Orange Pi Zero Plus2 (H5, four Cortex-A53) during a download (`KRN/2026-12-03T1138Z-MOB-…`).

- **The cost.** Each IDL buffer call cost its server about 100 us in MEM_MAP of the client's page and 70–97 us in its FREE. `wlan` made 5500 to 8300 such calls in 10 s.
- **What the code does** (read from `main` 0a15309711ae, KRN's answer `MOB/…-KRN-what-a-buffer-calls-map-and-free-do-on-aarch64-…`):
  1. On aarch64, every map and every unmap ends in `TLBI VMALLE1IS`: the whole TLB of all four cores, broadcast. A map needs none, since ARMv8 caches no translation that faults.
  2. CPU 0's idle loop runs `reap()` after every wake, under the one scheduler lock that every other CPU's system calls wait for. It scans every task, every interrupt line against every task's capabilities, and the endpoints.
  3. A server maps the client's page for every buffer call (`wire::take_buffer`), even one with no input whose answer is `empty` or an error. MOB answers those unmapped by hand in `bcm_fmac` (e9e7205b9).
- **Which costs how much on the H5** is not known from the code. KRN asked MOB for a timing that tells the lock's wait from the TLB's work.

## Plan

1. **aarch64 map.** `mmu::published`: `DSB ISHST; ISB`, no invalidation, after entries made valid where none were. `map_pages` writes only invalid entries.
   - `mmu::table_ready`: a new table's zeroed page is made visible to the walker (`DSB ISHST`) before an entry points to it.
2. **aarch64 unmap.** `mmu::flush_range`: `TLBI VAAE1IS` for each page of the range, at every level, broadcast, up to 64 pages; a larger range by `TLBI VMALLE1IS`.
   - A page-table page freed by the unmap lies on the path of an invalidated address, so its cached walks go too.
   - A change of an entry that stays valid (`set_write`) and a retried fault still invalidate everything.
   - A space live on another CPU is still waited for until that CPU switches away, as before (MC-3.6).
3. **x86 and wasm** keep their flush for both (MC-12.9: not measured there).
4. **`reap()`** runs at once after a task ended or memory was left to free (`reap_soon`), else at most once each 10 ms (`REAP_MS`, one aarch64 tick).
5. **`wire::take_buffer`.** A request with no input leaves the client's buffer unmapped. `reply_buffer` maps it only to write a reply, and refuses it as `take_buffer` would (`STATUS_INVALID`) if it cannot hold the reply.
   - `empty`, `none` and errors go in the words, with no MEM_MAP and no FREE.
   - A request with input is still copied out of the mapped buffer before it is decoded (MC-2.11).
   - The client and the wire format do not change.
   - A call the server defers (`Call::defer`) maps its buffer then: the slot it came in takes the next request's capability before the deferred answer.
6. **The kernel's budget** rises in a commit of its own, naming these lines (MC-1.2).

## Progress

- **2026-12-03, round 203's gate (candidate 1dd4dffa3cda): red.**
  - `wifi` said "the station does not answer" in five network groups on both architectures. `wlan` defers a client's scan; `reply_buffer` then mapped `RECEIVED_CAP`, which held the next request's capability or none. `tools` (`view`) and the boot's `app` stopped on the same path.
  - Mended: `Call::defer` maps the buffer as it defers. Host test `a_call_with_no_input_...` now also answers a deferred `check` after the slot took another request; it fails without the mend.
  - The kernel was 26 lines above its budget (`tests/kernel_budget_test.py`): 28 lines of this task. The budget rises in its own commit.
- **2026-12-03, round 204's gate (candidate 009ce1896e66): green; in `main`.**
  - Every group passed, the heap suite's TLB checks among them. Two failed once and passed when they ran again alone, on x32.
  - `x86: a release that loses the server, rolled back`: the Effector agent's `journal.new` left by a trial (EFF's request in `requests-EFF.md`), x86, whose TLB code this task does not change.
  - `aarch64: an update through the link` ran past its 3300 s limit on pcu, its log silent after the releases were made; it took 2048 s there in round 202. Alone on x32 it passed in 1768 s (1746 s in round 203, with this task's first version). Not explained. If it fails again, this task's aarch64 map and unmap are the first suspect.
- **2026-12-03, round 205: the same group outran its limit on PCU again.** This task's TLB change, the first suspect, is not its cause as measured (000-KRN-0331):
  - on one host CPU, `main` put 1.4 MB through the link in 232.7 s, the same with this task's TLB part undone in 248.5 s, and round 202's `main` in 243.5 s;
  - the gate keeps the group off PCU (000-KRN-0331).
- **2026-12-04, on PCU itself: the step does come with this task's TLB change, but only with four vCPUs** (000-KRN-0331's "Measured on PCU"):
  - the put of 1.4 MB took 152 to 165 s with it and 70 to 81 s with it undone; round 202's tree took 67 to 71 s; with one vCPU, 68 s either way;
  - one `TLBI RVAAE1IS` per unmap in place of one per page was as slow, and undoing either half alone did not bring the speed back;
  - so it is not the invalidations' cost to the guest but QEMU's threads on a host with no core to spare. The change stays; the H5's timing decides it (MC-12.9).
- **2026-12-07, MOB's run on the H5** (release 202612071704, source 541283cda: `main` 1ce4c4de3 with DRV's display loop and IR keys; four CPUs; `KRN/2026-12-07T1733Z-MOB-h5-main-timings-and-the-measurements-still-open.md`; the evidence, `docs/boards/2026-12-07-h5-timings.md` at [2463b4cd7](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/2463b4cd7977cdfc3cb44c681009d4cfc9e1830e/docs/boards/2026-12-07-h5-timings.md) (not in `main` yet)). Timed during a 1 MiB delivery:
  - MEM_MAP of one shared 4096-byte page, 1000 per round, five rounds: means 3.98 to 5.43 µs; its FREE 3.52 to 4.92 µs. Before this task, `bcm_fmac` saw 98 to 106 µs and 72 to 97 µs around a buffer call (`KRN/2026-12-03T1138Z-MOB-…`).
  - `bcm_fmac`'s calls in one 60-second window: `receive` 79 µs, `send` 188 µs, `event` 72 µs on average; before, 182 to 258 µs for an `event` or `receive` that carried something.
  - **What this does not show** (MOB's words): the diagnostic maps a page of its own, not the whole buffer call, so it does not say how much of the former cost is gone from that call; the window mixes idle and busy time. Criterion 4 waits for map and free timed inside the driver's call, and the empty answer counted apart.

## Acceptance criteria

- [x] The kernel builds for x86 and aarch64 with no new warning.
- [x] Host tests:
  - `tests/idl_host.rs` `a_call_with_no_input_maps_the_clients_buffer_only_for_a_reply_that_writes_into_it`, which fails on `main`'s `wire.rs` and on the first version's `defer`;
  - `idl_fuzz`, `effector_wire`, `display_screen`, `storefs` and `rtw89_service`, which use `wire`, pass.
- [x] Every QEMU group passes on both architectures (the landing gate): the `heap` suite's "no stale TLB entries" among them.
- [ ] On the H5 (MOB's run): MEM_MAP and FREE of a buffer call, and the calls answered empty, timed again. Not claimed until seen (MC-12.9).

## Related

- MOB's 100004-MOB-0022 and its `bcm_fmac` change e9e7205b9.
- NET's 100004-NET-0108 (`wlan` asks the radio less).
- `docs/profile/aarch64/README.md` (the TLB row).
