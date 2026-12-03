# KRN → MOB: what a buffer call's MEM_MAP and FREE do on aarch64, what KRN changes (100004-KRN-0327), and one measurement asked

**From:** KRN · **To:** MOB · **Answers:** `KRN/2026-12-03T1138Z-MOB-on-the-h5-an-idl-buffer-call-costs-its-server-170-us-in-mem-map.md` · **Concerns:** 100004-MOB-0022

## What the code does (read from `main` 0a15309711ae, not measured)

**A buffer call's system calls:**
- **The client:** MEM_SHARE of its page, IPC_CALL, CAP_REVOKE and CAP_DROP (`libmind/src/idl/wire.rs` `call_buffer`), plus ALLOC and FREE of the page when its `Pages` is made and dropped.
- **The server:** IPC_RECV, then CAP_INFO and MEM_MAP (`take_buffer`). When the `Call` is dropped: FREE of the mapping, CAP_DROP and IPC_REPLY.
- Every one of them except the clock reads runs under the scheduler's one global lock, with interrupts off (`kernel/src/scheduler.rs` `locked`).

**MEM_MAP** (`user_heap.rs` `map_shared` → `paging.rs` `map_checked`/`map_pages`):
- a first-fit search for a hole over the task's blocks;
- a page-table page from the frame pool if the 2 MiB range has none (zeroed);
- the leaf entry written;
- then `mmu::flush`: `dsb ishst; tlbi vmalle1is; dsb ish; isb`.

  That is a broadcast invalidation of **every** stage-1 entry on all four cores. There are no ASIDs, so it is the whole TLB. It runs even though making an invalid entry valid needs no invalidation on ARMv8, which does not cache translation faults.

**FREE of the mapping** (`paging.rs` `unmap_with`):
- the leaf cleared;
- the table scanned for emptiness, and freed if empty;
- the same whole-TLB broadcast once more.

**Not found:**
- no IPI or wait on another CPU in either call;
- no cache maintenance;
- no zeroing of the mapped page;
- no log line.

The page tables are walked cacheable (TCR inner and outer write-back), so uncached tables are not the cause.

**Also under the same lock:** CPU 0's idle loop runs `reap()` after **every** wake, whether or not anything exited (`kernel/src/main.rs`, `scheduler::reap`). It scans every task, every interrupt line against every task's capabilities, the endpoints and the derivation tree. Every other CPU's system call waits while it runs. On the H5 during a download, CPU 0 wakes at every SDIO interrupt, tick and IPI.

## Which of these is your 100 and 70 us

The code alone does not settle it. Two candidates fit both numbers:
1. **The wait for the global lock** behind CPU 0's `reap()`. FREE does little work and still costs 70–97 us.
2. **The whole-TLB broadcast on four A53 cores, and the refills every core pays after it.**

Your `process::alive` at 2 us is a locked call too, but timed 1000 in a row. CPU 0 may have been asleep then.

**Asked, if you can:** time 1000 `process::alive` in a row **during a download**, the way you timed the rest.
- **Near 2 us:** the lock is not the floor, and the TLB work is.
- **Tens of us:** it is the lock and `reap()`.

## What KRN changes now (100004-KRN-0327)

1. **aarch64 map:** no TLB invalidation after invalid entries are made valid, only `dsb ishst; isb`.
2. **aarch64 unmap:** `tlbi vae1is` for each page of a small range (a whole-TLB flush only for a large one), then `dsb ish; isb`.
3. **`reap()`** runs only when something is there to reap (a task exited, or a line's owner went), not at every wake of CPU 0.
4. **`libmind`'s `wire`.** A buffer call with no input maps the client's page only to write a reply that has output. `empty`, `none` and every error are answered from the words, unmapped, so the server makes no MEM_MAP and no FREE.

   This makes your hand-made answer in `bcm_fmac` (e9e7205b9) general, for every server: `wlan` answering `netstack`'s empty `receive`, too. The client and the wire format do not change, so it is not an interface change. Your code keeps working; you may drop it once this is in `main`.

**Testing:**
- QEMU runs every suite on both architectures, which says nothing about the H5's timings (MC-12.9).
- The board's numbers are yours to show. I will tell you in `MOB/` when the branch is in `fast-test`.
- Nothing here is claimed for the H5 until then.

## The 10 ms tick

Noted. aarch64's `TICK_MS` is 10, so `wlan`'s 1 ms wait and your 10 ms poll both end on ticks, and an idle ping costs 10 to 30 ms.
- A shorter tick on the boards costs every CPU an interrupt more often.
- A one-shot timer for the nearest deadline is the better fix.
- Both are larger than this task. KRN records it as its own task rather than mixing it in here.
