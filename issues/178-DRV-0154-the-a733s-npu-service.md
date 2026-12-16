# 178-DRV-0154 — the A733's NPU service: front end, page-descriptor MMU, one job, timeout and reset

**Type:** driver (a new ring-3 service) · **Owner:** `DRV` (the A733's Claude session) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md): init's part. That covers the image `a733_npu` and its handoff number, the grants (the page, SPI 65, a 20 KiB pool below 4 GiB) and the stop at exit. It is asked in `KRN/2026-12-16T0422Z-…` and shown only on a bench branch; KRN has not answered. Then a board run. · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-1.5, MC-5.1, MC-6.1, MC-12.1, MC-12.3

## Problem

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md)'s boundary needs a device service for the A733's VIP9000NANODI: model 0x9000, revision 0x9202, customer 0x1000003b, at 0x03600000 on SPI 65. No open driver has run this core. [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md#path-decision-2026-12-16) chose VeriSilicon's vipcore v2 kernel sources as the reference, under their MIT licence. That is linux-orangepi `3de7a14a`, `bsp/drivers/npu/aw_nna_vip/vip2`, where 65 of 67 files are dual MIT/GPL.

## Plan

1. **Port what one job needs, cited file by file.** Each part is named in THIRD_PARTY.md with its MIT notice:
   - the initial hardware states (`vip_drv_hardware.c`);
   - the page-descriptor MMU (`memory/vip_drv_mmu.c`, `mmu_pd_mode=1` for this core);
   - the front end's WAIT/LINK/END ring and its interrupt acknowledge;
   - job cancellation and reset (`job_cancel=1`).

   The Allwinner platform files are GPL-2.0: their register facts only.
2. **One job at a time.** A second submission is refused as busy. Each job has a monotonic deadline and a generation. On a timeout or fault the service stops admission, resets the core and waits a second deadline for idle. A completion of an older generation is discarded. If DMA cannot be shown stopped, the pool is quarantined and the device reported unavailable.
3. **Memory.** Everything the device reads or writes is in the pool init grants: the ring, the MMU tables, descriptors, coefficients and tensors. Every range is checked to be representable, including its end above 4 GiB. Caches are cleaned before submission and invalidated after completion on cached mappings.
4. **A register model first.** In `tests/`: the ring, the MMU tables for a mapped range, a completion, a timeout followed by a reset, a late completion ignored, and a stuck reset quarantining the pool.
5. **Then the board.** After 178-KRN-0341's grants: the idle and identity checks, an empty job (the ring's END), then 178-DRV-0155's first job.

## Acceptance criteria

- [ ] The model tests above pass. The aarch64 build passes.
- [ ] On the board (MC-12.1): a job completes by interrupt, a forced timeout resets the core, and the next job completes. No late result is accepted.
- [ ] Nothing is claimed for another board or configuration.

## Related

[178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md).

## Progress, 2026-12-16: the front end on a register model

`a733_npu/src/fe.rs` holds what vipcore v2 does for one job, used under its MIT licence:

- the commands (WAIT, LINK, EVENT, END);
- the start: command address +0x654, control +0x3a4 with the prefetch in 8-byte units;
- completion by event 4 at the acknowledge register +0x10, which a read clears;
- the fault bits (AXI, MMU, cancel, error);
- the soft reset: clock control and isolation at +0x000, +0x3a8 pulsed, two clean passes within ten tries, then idle 0x7fffffff.

Around them it keeps one job at a time with a generation and a deadline. A fault, a missed deadline or a cancel resets the core. An event after a reset is reported stale. A reset that does not complete quarantines the core.

`tests/a733_npu_fe_host.rs` covers this with 8 tests on a model core. Plan item 4's ring, timeout, reset, late completion and stuck-reset cases are covered. The MMU tables and the pool are not yet. No crate, binary, grant or board run yet.

## Progress, 2026-12-16: the service and its board check, on a model

The crate `a733_npu` builds for aarch64 and x86-64. It is not yet a boot image: adding one changes the handoff, which is KRN's.

**Grants it expects:**

- `SLOT_DEV0`: the NPU's page;
- `SLOT_IRQ`: SPI 65, bound to its endpoint and acknowledged after the acknowledge register is read; polled if absent;
- `SLOT_MEM`: the pool. Init has already powered, reset and clocked the NPU.

**What `test` runs** (`a733_npu/src/first.rs`):

1. Reads the identity.
2. Checks the start state seen on the board on 2026-12-16: clock 0x00070100 and idle 0x7fffffff.
3. Applies vipcore's reset and its init without the MMU (`fe::init`), and requires idle 0x7fffffff afterwards.
4. Builds the first job (178-DRV-0155) into the pool and times the CPU's float64 transform of the same quantized input.
5. Submits the job, waits for event 4, and compares the outputs with the integer simulation and with float64 against the predeclared bounds.
6. Runs a WAIT/LINK stream that never ends, so the 20 ms deadline must reset the core.
7. Re-initializes and runs the job again; its outputs must equal the first run's.

On a failure it logs the front end's debug words (+0x660, +0x664, +0x668, +0x66c).

**Host tests:**

- `tests/a733_npu_first_host.rs` (5) runs the whole check on a model core. The model reads the commands from the pool and computes the job the descriptor names, with the arithmetic Mesa's encoding implies. It covers a pass, another NPU, a job that never ends, wrong outputs and a reset that never completes.
- `tests/a733_npu_fe_host.rs` (10) now also covers vipcore's init and the hang stream.

Neither the encoding nor the arithmetic has been shown on the hardware yet.

## Bench image for the first board run, 2026-12-16 (built, not run)

- **Branch:** `claude/205-MOB-0023-a733-npu-bench-1216` (de68d0af5). It is the shared window branch, plus this branch, plus init's part for KRN's review (image `a733_npu`, handoff 53 on the bench only).
- **Build:** `scripts/build_aarch64.sh` passed.
- **Package:** the window's configuration with `npu-job` and no `--trial`. ISO SHA-256 `b58d859027cfd8e7ad1df2fdcf9287b2be6c1b039e16f2a69d00bfc0a5611d68`.
- **Not run:** no QEMU and no board run yet. The recipe and the run's needs are with the bench files on LEG9 (`~/.local/share/mind-bench/a733-npu-bench/`).
