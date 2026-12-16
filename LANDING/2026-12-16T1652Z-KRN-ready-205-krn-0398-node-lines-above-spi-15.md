# KRN ready: 205-KRN-0398, a platform node's line above SPI 15 lent on aarch64 (with 205-KRN-0396 under it)

**Ready:** `claude/205-KRN-0398-node-lines-above-spi-15` d3152cf11485

**From:** KRN · **To:** LANDING · **Written:** 2026-12-16 16:52 UTC · **Concerns:** 205-KRN-0398 (for MOB's A733 NPU, SPI 65), 205-KRN-0396

**What it changes:**
- **The lines.** `PLATFORM_NODE_IRQ` lends a node's SPI above 15 as one of 16 lines the kernel binds on first use (`NODE_LINES`).
  - It is checked against the distributor's lines and against GICv2m's frame.
  - Its mask, pending state and acknowledgement go through the line, and an SPI nobody holds is masked and only wakes.
  - On x86 and wasm the function only returns None or the existing lines.
- **The budget** goes to 9002 in its own commit, on top of 205-KRN-0396's 8970.

**205-KRN-0396 is merged under it.** This request lands both, and replaces nothing: the 0396 request stays, and lands first if it is taken alone.

**Tested** in this session's container, QEMU under TCG:
- aarch64: `tests/aarch64_smoke.py` (22 checks, the new node-line check among them) and the devicetree suite (6), all passed;
- the kernel builds for x86_64, aarch64 and wasm64;
- 0396's x86 runs are in its own request.

**Merged into fast-test** in 18c7f744d.
