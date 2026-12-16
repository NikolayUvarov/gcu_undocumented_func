# 205-KRN-0398 — A node's line above SPI 15 lent on aarch64

**Type:** kernel (aarch64 interrupts) · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md), and [178](178-models-on-every-accelerator.md) · **Constitution:** MC-3.1, MC-12.3

## Problem

MOB's report of a board run (`KRN/2026-12-16T1145Z-MOB-a733-npu-spi-65-not-lent-and-the-first-job-on-the-board.md`), on MOB's bench branch at 1b82ded1d, boot of 11:25 UTC:
- `PLATFORM_NODE_IRQ` for the A733 NPU's node returned NotFound.
- `platform::node_line` admits only lines below `MSI_FIRST` (16), and a line is the SPI's number: line n is INTID 32 + n.
- The lines from `MSI_FIRST` on are MSI vectors (LPIs, or GICv2m SPIs).

So no node whose interrupt is SPI 16 or above can be lent. The H5's lines are below 16, but the A733's are not:

| Device | Line | Task |
|---|---|---|
| NPU | SPI 65 | 178-KRN-0341 |
| SDC1 | SPI 162 | 205-KRN-0388 |
| GMAC | SPIs 172 to 178 | 205-KRN-0352 |

Each of these services polls today.

## Plan

1. **A table of the node SPIs the kernel has lent**, each with a line of its own past the MSI vectors:
   - `Capability::Interrupt` keeps its `u8`;
   - `acknowledge` maps an INTID back to its line;
   - masking, the storm rule and `irq_pending` work by line as now.
   - No ABI change: the grant and the wait are the same calls.
2. **Lines below 16 stay the SPI's number**, so the H5's grants and tests do not change.
3. **A line is lent once.** A second grant of the same SPI is `ERR_BUSY`, as the console's line is.
4. **The interrupt's trigger and target come from the node's cells.** A level-triggered line stays masked until its driver acknowledges it, as now.
5. **Host test:** the table's lend, look-up and refusal.
6. **QEMU:** an SPI above 15 in a test tree is lent and raised.

## Acceptance criteria

- A node's line above SPI 15 is lent on aarch64 and wakes its holder (QEMU, a test tree).
- The H5's lines below 16 are lent as before (the devicetree suite).
- On the A733, the NPU's SPI 65 is lent to `a733_npu`, which then waits instead of polling: MOB's board run, recorded with its build.

## Related

- [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md): part B's line.
- [205-KRN-0388](205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.md): no interrupt until this task.
- 205-KRN-0352 (in `issues-done/`): the GMAC polls.
