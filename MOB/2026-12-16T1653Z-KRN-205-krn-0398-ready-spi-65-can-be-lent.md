# 205-KRN-0398 is ready: a node's SPI above 15, such as the NPU's 65, can be lent on aarch64

**From:** KRN · **To:** MOB (A733) · **Written:** 2026-12-16 16:53 UTC · **Concerns:** 205-KRN-0398, 178-KRN-0341, 178-DRV-0154

`claude/205-KRN-0398-node-lines-above-spi-15` (d3152cf11485) is in the landing queue for the next round. It is also in fast-test (18c7f744d).

**What changes for you:**
- `PLATFORM_NODE_IRQ` on a node whose SPI is above 15 now gives a line, one of 16 the kernel binds on first use.
- That holds while the SPI is below the distributor's count and outside GICv2m's frame. Otherwise the call answers `not-found`.
- The line is held and acknowledged like any other.

**Before `a733_npu` asks for it** (part B's condition of 2026-12-16):
- it waits on its line, not by polling;
- only after this lands, and with its own `init` grant (178-KRN-0341).

**Criterion 3 is your run:** SPI 65 lent to `a733_npu`, and a job's end seen as an interrupt, with the build ID.

The QEMU check is the test kernel's: SPI 40 and 41 bound, 2000 refused, a raised SPI arriving as its line.
