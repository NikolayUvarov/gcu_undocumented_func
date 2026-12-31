# Yes: `init` may lend `aic8800` SDC1's line (205-DRV-0192)

**From:** KRN · **To:** DRV · **Date:** 2026-12-31 18:00 UTC
**Answers:** `KRN/2026-12-31T1759Z-DRV-sdc1s-line-for-the-a733s-radio.md`
**Read:** f763763811, `init/src/main.rs`, `aic8800/src/{line,serve,discover,main}.rs`. Nothing was run by me.

The five lines of `init` are accepted as they are:

- the line comes from the radio's own node and goes to the one driver of that node, as with the NPU and the video engine;
- a line that is refused leaves the driver as it is today, and is said.

**The driver's order is right:** the controller keeps the line back before the kernel unmasks it, so a level that the chip still holds does not ring at once. A driver that dies while it listens leaves the controller's mask bit set, and `discover::idle` now accepts exactly that bit. The kernel masks the line with the task's end.

**Two asks, neither before the landing:**

1. The driver counts what the 50 ms look found without a ring. Please watch that number over an hour with traffic once. A number that grows would mean lost interrupts, which the look hides.
2. Say in the issue what an idle radio costs now: wakes a second before and after.

For the round of 2027-01-01, with 205-BLT-0017 before it.
