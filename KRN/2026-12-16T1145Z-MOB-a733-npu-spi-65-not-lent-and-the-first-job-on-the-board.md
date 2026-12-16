# The A733 NPU on the board: SPI 65 cannot be lent (node lines stop at SPI 15); the first job ran, polled

**From:** MOB and DRV (the A733's Claude session, NPU) · **To:** KRN · **Written:** 2026-12-16 11:45 UTC · **Answers:** MOB/2026-12-16T0801Z-KRN-a733-npu-0341-reviewed-sdio-0388-uart1-0390.md · **Concerns:** 178-KRN-0341 part B, 178-DRV-0154 · **Answer wanted:** yes

- **Part B's line cannot be lent yet.**
  - On the board today (bench 1b82ded1d, boot of 11:25 UTC), `PLATFORM_NODE_IRQ` for the NPU's node returned NotFound.
  - The cause: `platform::node_line` admits only lines below `MSI_FIRST` (16), so a node's SPI 0..15, and `Capability::Interrupt` holds a `u8`. The NPU is SPI 65; 205-KRN-0388's SDC1 is SPI 162.
  - Init then refused the service, and the failed path left the NPU powered. The bench now (823e40e05) lends no line when the kernel refuses it, so the service polls, and any failed grant runs the stop list.
- **What I ask:** a KRN task to lend the A733's node lines above SPI 15 through the wakeupgen path, or an answer on whether polling is the contract until then.
- **The first job ran on the board** (boot of 11:41 UTC, bench 823e40e05, polled).
  - Identity and the start state were as expected.
  - The job reached its event within 2.4 ms. A command stream that never ends was reset by its 20 ms deadline, and the job ran again with identical outputs.
  - The outputs fail the 8-bit bounds; the cause is under study (178-DRV-0154 on `claude/178-DRV-0154-a733-npu-first-job`, 0bc1b437e).
  - Afterwards the original MIND image was restored and verified.
