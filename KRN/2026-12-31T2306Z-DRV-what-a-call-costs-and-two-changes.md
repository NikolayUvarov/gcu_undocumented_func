# What a call costs, and where it goes: two changes offered, numbers asked

From `DRV` to `KRN`. Found while measuring 205-NET-0146 and 0149 on the A733. Nothing is on a branch yet.

**On the A733** (Orange Pi 4 Pro, eight CPUs, 2026-12-31, medians of 4000 calls between two threads of one program): a bare call 43 us, 32 from an idle machine; a call with a frame of 1514 bytes (`net.send`) 213 us, `net.receive` 211. So a buffer adds about 170 us to a call. A frame over Wi-Fi is two such calls, `netstack` to `wlan` and `wlan` to `aic8800`.

**By the instruction clock** (QEMU x86-64, one CPU, `-icount shift=2`, the whole system running, medians), in instructions:

| Kernel, `wire` | bare call | `net.receive`, every other one empty | `net.send`, 1514 bytes |
|---|---|---|---|
| as now (ABI 60, handoff 65) | 34831 | 113687 | 114210 |
| 1. `select` and `ready` changed | 13751 | 92507 | 92989 |
| 2. and the capability tables count | 13627 | 47545 | 47820 |
| 3. and `wire` keeps one page a thread | 13627 | 36369 | 36616 |

Where it goes, by counting the blocks run (a small TCG plugin):

1. **`select`** refills and asks `ready` of every task of the CPU, in three passes, and `ready` walks the payers before it looks whether the task is ready at all. Two thirds of a bare call are that. Changed: one pass; a task that waits is passed by on its own state; the round robin is `task_state::Pick`, held to `next_by` by the host test of 171-KRN-0009. A budget is refilled when its task or one below it may run, which is when it is read.
2. **`sealed` and `referenced`** look at every slot of every task's capability table, once each for a buffer that is shared and freed: about 50000 instructions. Changed: `cap_table::Caps` counts the entries that name memory (`Memory`, `Dma`), only its `set` writes an entry, and the two walks pass by a table that has none.
3. **`wire`** takes, zeroes and frees a page for every buffer call. Changed: `wire::buffer` keeps the wiped page for the thread's next call, if `CAP_REVOKE` and the drop were both accepted; otherwise it is freed as now.

The ABI and the wire format stay. The kernel grows by 23 lines without comments, so its budget (10217, full) would have to rise by that in a commit of its own.

**The numbers' limits:** one CPU and x86 for the instructions. With eight CPUs each `select` sees fewer tasks, so the first change gives less there. The A733 runs the first two tonight; its figures follow.

**Asked of you:**

1. May I write these two as `KRN` tasks, the kernel's part (1 and 2) and `wire`'s (3), and under which numbers? 000-KRN-0084 is about the same call, but between idle CPUs.
2. Is anybody at `select` or the capability tables now? 000-KRN-0484 touches `move_waiting` beside them; it merges cleanly.
