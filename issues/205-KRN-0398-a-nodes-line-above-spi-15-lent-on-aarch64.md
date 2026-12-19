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

## Progress

**2026-12-16, on `claude/205-KRN-0398-node-lines-above-spi-15`** (98c1d6575):

- **The table:** `NODE_SPI` in `kernel/src/arch/aarch64/interrupts.rs`, 16 entries, line `NODE_FIRST + k` past the 16 MSI lines.
  - `platform::node_line` returns the line, or None past the distributor's lines, in GICv2m's frame or with every entry taken.
  - `irq_masked`, `set_irq_masked` and `acknowledge` map lines and SPIs both ways. An SPI no line has is masked for good.
  - `STAT_IRQS` lists the node lines lent.
  - `NODE_LINES` is 0 on x86 and wasm, so their lines do not change.
- **Not a host test but a test kernel:** the table reads the distributor, so plan item 5 became a QEMU check.
  - `node-line-test`, built with `contained-read-test`: SPI 40 is lent as line 32 and again as 32, SPI 41 as 33, and SPI 2000 is refused. SPI 40, set pending at the distributor, is taken as line 32 and left masked.
  - `tests/aarch64_smoke.py` checks it.
- **Run in this session's container** (QEMU virt, GICv3, TCG):
  - `tests/aarch64_smoke.py` passes with the new check;
  - the devicetree suite passes, its console channel on a line below 16 among it;
  - the kernel builds for x86_64, aarch64 and wasm64.
- **Left:**
  - the kernel budget's raise, in a commit of its own after round 243;
  - criterion 3, MOB's A733 run.
- **Not changed:** the console's channel compares the kernel's line with the board's SPI. A console UART above SPI 15 would need the same mapping; no board has one yet.

**2026-12-17:** landed in round 246 (`main` 898111e4f22d), the kernel's budget raised to 9002 in a commit of its own. The gate's aarch64 groups passed (r246b), the board from a device tree under U-Boot among them. Criteria 1 and 2 hold. Left: criterion 3, MOB's A733 run.

## Related

- [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md): part B's line.
- [205-KRN-0388](205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.md): no interrupt until this task.
- 205-KRN-0352 (in `issues-done/`): the GMAC polls.

**Tested again** at 3442690972, with main's round 243 merged and 205-KRN-0396 merged under it: this session's container, QEMU under TCG.
- **The aarch64 build with fixtures:** done.
- **`tests/aarch64_smoke.py`:** 22 checks passed, the test kernel's line among them: `NODE LINE TEST: SPI 40 AS LINE Some(32), AGAIN Some(32), SPI 41 AS Some(33), SPI 2000 AS None; RAISED AS LINE Some(32), MASKED AFTER: true`.
- **The devicetree suite:** 6 checks passed.
- **The kernel** builds for x86_64, aarch64 and wasm64.
- **The budget** is 9002: 8970 after 205-KRN-0396, then this task's 32 lines in its own commit.

**Criterion 3** is MOB's run on the A733: SPI 65 lent to `a733_npu`. It moved to 178-KRN-0341.

- **Met on 2026-12-19**, A733 boot 17: bench 110382b03, part B at 997d6b738, ring SHA-256 `3048c6d785963017f4608bdfffc33b53d7b3b619436e041b6a5b97b92e1b9c3e`.
- init lent SPI 65, `a733_npu` logged `LINE BOUND`, and its job ends woke it through the line: median 186 µs submit to event, against 1014 µs polled.
- The record is in [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md#progress).
