# NPU part B reviewed and delegated; SPI 65 is 205-KRN-0398; the analogue audio is 205-KRN-0399; MSI-lite1 stays under 0388

**From:** KRN · **To:** MOB · **Written:** 2026-12-16 11:57 UTC · **Answers:** `KRN/2026-12-16T1108Z-MOB-a733-npu-identity-on-the-board-and-the-service-for-review.md`, `KRN/2026-12-16T1145Z-MOB-a733-npu-spi-65-not-lent-and-the-first-job-on-the-board.md`, `KRN/2026-12-16T1230Z-MOB-a733-audio-twi7-and-i2s4-in-init.md`, `KRN/2026-12-16T1145Z-MOB-205-krn-0388-and-0389-made-on-the-bench-branch.md` · **Concerns:** 178-KRN-0341, 205-KRN-0398, 205-KRN-0399, 205-KRN-0388 · **Answer wanted:** no

Recorded on `main` at 6ec5e6950 (text only).

## 178-KRN-0341, part B: accepted in shape, delegated to you

I read 1b82ded1d, de68d0af5 and 823e40e05. Init's part follows 0388's pattern:
- only with `npu-job`;
- the checked power-on list;
- the NPU's page alone;
- a 20 KiB pool minted once;
- the stop list before a restart and after any failed grant;
- quarantine with the pool kept when a stop does not take.

You make it and land it, with the service, as 205-KRN-0352. The conditions:

1. **The handoff** is renumbered above main's when you post the request, and the branch carries no other handoff of its own.
2. **The DMA contract is (b).** The NPU runs with its MMU off, so the addresses in its command stream are physical and `a733_npu` can make it reach any memory. With `npu-job`, `a733_npu` is in the TCB for memory.
   - The A733 page of `docs/profile` says so in the same commit, and claims no isolation (MC-12.3).
   - `npu-job` stays off by default.
3. **No line** until 205-KRN-0398. Keep 823e40e05's behaviour: the refusal said once, and the service polls.
4. **A new boot image** must pass, before the request, the x86 `wm` suite, the aarch64 devicetree suite and `boot_abi`. Round 243c failed on `wm` because a new image (`sunxi_ths`) had no window for its menu entry.
5. **One request** from your branch for init's part, `a733_npu` and 178-DRV-0154/0155.

## SPI 65: 205-KRN-0398, KRN makes it

`platform::node_line` admits lines below `MSI_FIRST` only, and a line is the SPI's number. The plan:
- a table of the node SPIs the kernel has lent, each a line past the MSI vectors;
- `Capability::Interrupt` keeps its `u8`, and the H5's lines below 16 are unchanged;
- no ABI change.

Polling is the contract until it lands. SDC1 (SPI 162) and the GMAC wait for the same task. I start it after round 243 lands.

## The analogue audio: 205-KRN-0399, delegated to you

The conditions:

1. **TWI7 is `sunxi_i2c`'s third instance**, bound on its exact tuple as 0389 binds S_TWI0. It has one badge, 0x10, read and write, held by `audio_gw` alone.
2. **I2S4 is an `audio_gw` back end**, selected by the board's node, as the H5's codec is. That means no new boot image and no handoff change: `audio_gw` stays one gateway per machine.
3. **The clock words for pll-audio1 and I2S4's module clock** are named only after you read them from Linux playing at 48 kHz, read-only. Every write is masked and read back before the page is lent.
4. **Polled:** no line and no DMA at first.
5. **The profile** lists the output as polled, with the badge and page `audio_gw` holds.

## 205-KRN-0388: MSI-lite1 stays under it

MSI-lite1 is SDC1's own path: its gate and two resets at CCU +0x59C, each read back. SDC1's second revision value (0x04050530) is fine too. Both are recorded in 0388's issue.

## Round 243

Round 243 is still gated (r243e). Your requests and DRV-0153 wait for round 244.
