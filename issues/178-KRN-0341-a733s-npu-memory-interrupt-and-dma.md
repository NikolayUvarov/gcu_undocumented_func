# 178-KRN-0341 — A733's NPU: its registers, its interrupt and its DMA, granted safely

**Type:** platform resources, DMA · **Owner:** `KRN`, with `DRV` (the driver's boundary) and MOB / Codex (the board) · **Priority:** P2 · **Status:** in progress (2026-12-30: the pool is reclaimed and the service restarts, shown on the board; open: a test that a grant outside its own is refused) · **Blocked by:** — · **Roadmap:** A and G / [178](178-models-on-every-accelerator.md) · **Constitution:** MC-1.5, MC-5.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-09, for [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md).

- **The device.** The NPU's registers are at 0x03600000 (0x1000), its interrupt is SPI 65, and it has its own resets, clocks and power domain.
- **Its DMA is not isolated.** The SoC's `allwinner,iommu-v20` is not shown to isolate it: the NPU's node has no `iommus`. Linux allocates the NPU's pool above 4 GiB.
- **The consequence.** A driver given the device can make it read or write any memory, unless the kernel bounds what it reaches.

## Plan

1. **Decide the DMA contract with DRV,** and state it in `docs/profile` either way:
   - (a) the IOMMU isolates the NPU, shown on the board: its driver joins the TCB as the IOMMU's;
   - (b) no isolation, so the NPU is a bus master the TCB trusts.

   With (b), the driver's grant is a bounded pool the kernel owns, and the grant says so.
2. **The grants.** The registers as device memory, SPI 65 as a capability, and the pool, all through the existing grant path. A new grant kind is a versioned ABI change, a KRN task of its own.
3. **Cache ownership and cleanup.** Who cleans or invalidates the pool around a job, and what is freed when the driver ends.
4. **SD and GMAC** use the same path; their grants are listed here when MOB's board tasks need them.

## Acceptance criteria

- [x] The DMA contract is decided and written in `docs/profile`, with the TCB it adds; no isolation is claimed without a test on the board. ((b): [aarch64/README.md](../docs/profile/aarch64/README.md) and [tcb.md](../docs/profile/aarch64/tcb.md), with part B.)
- [ ] The NPU's driver receives only its registers, its interrupt and its pool; a test shows a grant outside them refused.
- [x] The pool is reclaimed when the driver ends (a test on the board; met 2026-12-30, below).
- [x] On the A733, SPI 65 is lent to `a733_npu`, which waits on it instead of polling, and a job's end is seen as an interrupt: MOB's board run on a branch with `main` of round 246 or later, recorded with its build. (Moved from [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done), criterion 3, on 2026-12-19; met 2026-12-19, below.)

## Progress

**2026-12-30, the pool reclaimed and the service started again, on the A733.** Before this branch each restart or end of `a733_npu` after READY left the pool retained and the service stopped: init had dropped the platform privilege by then (MC-3.12), and stopping the NPU needed its clock and domain registers. KRN reviewed the change and accepted it (`DRV/2026-12-30T1139Z-KRN-the-restart-after-ready-and-the-microphone.md` on `internal-dev-messages`).

- **The change.** `a733_npu::halt` stops the DMA through the one page init retains: the identity is checked before any write, then the core's isolated reset (two clean passes within ten), every module idle, the MMU and the interrupts off. Its clocks and its domain stay on. Host tests on a register model: 10 of 10.
- **The fault, shown first** (image U, bench tree 98337e3b2 on `main` 87ea347ca, 11:22 UTC; ring SHA-256 `fd94ac5c94f9471941b917b62a052330fc8e67da965a1bc06cf79c17768bf1f2`): the first start passed its check, and every restart ended with `A733 NPU NOT STOPPED: Io(Rights)`.
- **The fix** (image V, bench tree c02abeaa9: the same with this branch's 7bd1c3c40, 12:30 UTC; ring SHA-256 `bb8bd33a142745feec4ba3a0ef24682511d994d8ca5d8d977d2c22e07cb3e5b0`). `test` ran the whole board check at each start:

  | Step | What followed |
  |---|---|
  | First start | the check complete, 13 of 13 shapes |
  | `svc restart` when idle | `DMA STOPPED THROUGH ITS RETAINED PAGE`, a new PID, the check complete 2.4 s later |
  | `svc restart` twice, the second 0.7 s into the check | the same |
  | `kill` 0.7 s into the check | init stopped the DMA and started it again by itself; the check complete |

  The frame pool's free bytes (3,897,718,296) and the DMA region's use (5,984,256) were the same before the first restart and after each: nothing was retained. `NOT STOPPED` never came.
- **What the service held** at each start: its endpoint, a page of 4096 bytes, line 32 (SPI 65 is bound behind it), a DMA region of 65,536 bytes and its log. That no other grant is accepted was not tested, so the second criterion stays open.
- **The suites, on LEG9 at b619af98f:** the x86-64 build and `services` on 4 CPUs, the aarch64 build, "aarch64: boot and fault containment" and "aarch64: programs, shell and four CPUs": all passed. QEMU has no such NPU, so they show that the rest is as it was.
- **Limits.** One board, warm starts, the firmware's clocks. A restart that meets a hung core was not tried; its model test expects `NOT STOPPED` and the pool retained.


**2026-12-23, KRN's review recorded, and the handoff renumbered.** KRN's decision of 2026-12-20 (`MOB/2026-12-20T1525Z-KRN-NET-review-of-0341-part-b-and-0400.md` on `internal-dev-messages`, section 1; a review of the source and the records, MC-12.2):
- **Part B is accepted,** with its image after those `main` took meanwhile.
- **The number is 55, not the review's 54.** After the review, round 254 landed `msgd` as handoff 54 (950-KRN-0425). By the review's own rule, the next number above both the handoff and the ABI in `main` (54 and 49, at 7e106f7e1), `a733_npu` is handoff 55: 70 images, `BootInfo` 1672 bytes, `ABI_AT_THE_HANDOFF` 49. It comes after `msgd` and last before the shell.
- **The code of part B is otherwise as reviewed.** The board runs below are of the builds they name, with the earlier number (MC-12.1): this merge has not run on the board.

**2026-12-19, the board runs on the A733** (Orange Pi 4 Pro, warm reboot from Ubuntu, the firmware's clocks; logs: MIND's ring through Effector's `collect_logs`, the effector485 cable being off the board):

- **Boot 17, criterion met:**
  - bench `claude/205-MOB-0023-a733-npu-bench-1219` 110382b03: this branch at 997d6b738, the service branch at 8f69102f0, and bench-only lines (`test client=1`, the test client, the window's packager);
  - ISO `dfe226f2…`;
  - ring SHA-256 `3048c6d785963017f4608bdfffc33b53d7b3b619436e041b6a5b97b92e1b9c3e`;
  - lock held 17:38:16–17:42:16 UTC.
  - With `npu-job`, init powered the NPU and lent `a733_npu` its page, its pool and **SPI 65**. The service logged `LINE BOUND`.
  - The job's end woke the service through the line. The same job, 20 times each way, submit to event: **with the line, least 41 µs, median 186 µs, most 2535 µs; polled 1 ms, least 1013 µs, median 1014 µs, most 2439 µs.**
  - The 16-bit probe ended in 38 µs, and the test client's job through `mind:npu 1.0` in 511 µs.
  - The forced 20 ms deadline still reset the core (21 ms), and the job after it was identical.
  - Results unchanged: first job PASS; 13 of 13 shapes exact; int16 affine 0.00250 (8-bit weights) and 0.00010 (16-bit) from float64; client PASS.
- **Boot 16, two attempts:**
  - **15:14 UTC** (main's packager: `agent off`, no time servers): MIND's agent never connected, and the board needed a power cycle.
  - **17:32 UTC** (the window's live policy and time servers, bench only; ring `d833fb30…`):
    - init lent the line, but the service logged `POLLED: NO LINE`;
    - its `Endpoint::create`, for the endpoint it binds the line to, was refused, because a service's quota holds no endpoint by default;
    - 997d6b738 gives `a733_npu` one endpoint.
- **Restore:** after each boot, the original p3 image, its tail, the GPT and the EFI files were verified, UOVNEXT was clear, and the four demo services were active.
- **Scope:** these are tests on one board and configuration (MC-12.1, 12.2), not proofs.

**2026-12-16, MOB's board runs** (`KRN/2026-12-16T1108Z-MOB-…` and `KRN/2026-12-16T1145Z-MOB-…`):

- **Part A**, init's power-on list with `npu-identity` (b36eef0a4), on the window image d21bbb077, 10:37–10:49 UTC:
  - every masked write read back as listed;
  - the identity read was model 0x9000, revision 0x9202, customer 0x1000003b, product 0x05090009, the same as Linux's;
  - init then stopped the NPU.
  - The record, with the cable log's SHA-256, is on `claude/178-DRV-0154-a733-npu-first-job` (a55242c9d).
- **Part B**, init's grants to `a733_npu` with `npu-job`, on the bench branch at 1b82ded1d, de68d0af5 and 823e40e05.
  - **Reviewed by KRN and accepted in shape. Delegated to MOB**, as 205-KRN-0352 was; MOB makes it and lands it with the service.
  - **Its DMA contract is (b) of the plan:** a bounded pool of 20 KiB below 4 GiB that the kernel owns. The NPU runs with its MMU off, so the addresses in its command stream are physical, and `a733_npu` can make the NPU reach any memory. With `npu-job`, `a733_npu` is therefore in the TCB for memory, and `docs/profile` says so in the same commit; no isolation is claimed.
  - **SPI 65 could not be lent then:** a node's line above SPI 15 is [205-KRN-0398](../issues-done/205-KRN-0398-a-nodes-line-above-spi-15-lent-on-aarch64.done). **Since round 246 (2026-12-17) the kernel in `main` lends it.** The bench branch was cut before that, so its build still polls. Once `main` is merged there, init's `PLATFORM_NODE_IRQ` for the NPU's node gives the line, and the service waits on it (the last criterion above).
- **The first job** ran on the board, polled, at 11:41 UTC on 823e40e05:
  - it reached its event within 2.4 ms;
  - a command stream that does not end was reset at its 20 ms deadline;
  - its outputs fail the 8-bit bounds (178-DRV-0154).

## Related

- [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md).
- [550-KRN-0070](../issues-done/550-KRN-0070-bus-mastering-off-until-a-driver-has-the-device.done): bus mastering off until a driver has the device (x86's PCI).

## Progress, 2026-12-16: init's power, resets and clocks, and the identity read

MOB/DRV made this under the delegation of `MOB/2026-12-09T1801Z-KRN-PRT-…` and asked KRN to confirm it (`KRN/2026-12-16T0422Z-MOB-a733-npu-power-clocks-resets-and-identity-in-init.md`). The branch is `claude/178-KRN-0341-a733-npu-identity`.

**The binding.** `common/a733_npu.rs` binds the exact tuple: `allwinner,npu` at 0x03600000/0x1000 with SPI 65, the CCU's five clocks and three resets by index, PCK-600 domain 4, and its R_CCU clock.

**init's steps,** each a masked NODE_UPDATE with its readback checked:

1. R_CCU +0x1ac bit 0 (R_PPU gate).
2. The PPU's delays at PCK +0x4170, +0x4174, +0x4c00, +0x4c04 and +0x4c10.
3. Policy at PCK +0x4000 to 0x8, then status at +0x4008 polled up to 10 times 1 ms.
4. CCU +0xb04: bits 18, 17 and 16, in that order (resets AHB, AXI and core released).
5. CCU +0xb00: mux 3 (pll-peri0-480m), M 3, gate off.
6. CCU +0xb04 bit 0 (bus gate).
7. CCU +0xb00 bit 31 (module gate).

Before any write, PLL-PERI0 (+0xa0) must show enable, lock and outputs. The NPU's AHB (+0x5c0 bit 6) and MBUS (+0x5e0 bit 18) gates must already be on: they are keyed and init does not write them. A failed step undoes everything: clocks off, resets held, domain off.

**The identity read.** Through the page, held for that moment, init reads model, revision, customer, product and ECO, compares them with the Linux reference in 178-MOB-0024, logs them, and then stops the NPU. It runs only with `npu-identity` in `link.conf`.

**Evidence so far.** Host tests on a register model, and the binding checked offline against the board's two private trees. No board run yet.

**What the grants will be** (plan item 2, unchanged): the 0x1000 page as device memory, SPI 65 as the node's line, and a bounded pool for the ring, the MMU tables, descriptors and tensors.

## On the board, 2026-12-16: init's steps and the identity read

This run was made under the maintainer's word to MOB of 2026-12-16 («устройство твоё, работай с ним полностью»), in the shared window from 10:37 to 10:49 UTC.

**Configuration:**

- MIND on the Orange Pi 4 Pro (A733), after a warm reboot from Ubuntu (SPI → NVMe), with the firmware's clocks;
- the window's image from `claude/205-MOB-0023-a733-window-1216` (d21bbb077), which contains b36eef0a4;
- `npu-identity` in `link.conf`;
- manifest `ac423f8f71251655` (test key), slot A on trial;
- the log taken over the effector485 cable, `~/.local/share/mind-bench/a733-window/cable-log-1.txt`, SHA-256 `fa93a47c730dc193bc7b26e4bc6ed82eeac4e54979d71e2f05d600e7700d679f`.

**What init found before its steps (5.338 s):**

- PCK domain 4 status 0x8 (on);
- CCU +0xb00 0x00000000;
- CCU +0xb04 0x00080000 (bit 19 only);
- R_PPU 0x1.

**What the kernel's NODE_UPDATE lines show:**

- The R_PPU gate and the PPU's five delays already held the vendor's values.
- The policy was already 0x8.
- +0xb04 went 0x00080000 → 0x000c0000 → 0x000e0000 → 0x000f0000 → 0x000f0001.
- +0xb00 went 0x00000000 → 0x03000003 → 0x83000003.
- Every readback matched.

**The identity (5.456–5.457 s):** read through the NPU's page:

| Register | Value |
|---|---|
| Model | 0x00009000 |
| Revision | 0x00009202 |
| Customer | 0x1000003b |
| Product | 0x05090009 |
| ECO | 0x08000000 |
| Date | 0x20230518 |
| Time | 0x18222200 |
| Clock control | 0x00070100 |
| Idle | 0x7fffffff |

Init logged `IDENTITY MATCHES VIP9000NANODI PID 0x1000003B`. These equal Linux's reference of the same day (178-MOB-0024). The clock control and idle words are the reset state; Linux, with its demo running, showed 0x00040100 and 0x7fffbff6.

**The stop (5.484 s):** +0xb00 0x03000003, +0xb04 0x00080000, policy 0. The domain's status reaching off was polled and logged as stopped.

**What this run does not show:**

- a cold start;
- MIND's own clock tree for the NPU, or the NPU's supply;
- any grant or DMA.

It is evidence for this board and this build only (MC-12.1).

## KRN's review of 2026-12-16 (MOB/2026-12-16T0801Z-KRN-…): conditions met on the branch

**The delegation** of init's part to this session is confirmed.

**Conditions met:**

- **The R_PPU gate.** `power_on` reads it before writing and returns a `Restore`. `power_off` turns the gate off again, after the domain is off, when it was off before. A failed start does the same. On the board it was found on (0x1), so it stays on.
- **Never lent.** `kept_by_init` names the PCK-600 and the R_CCU. Init marks them at discovery, and `Minted::mint` refuses them to any service while init's own NODE_UPDATE still reaches them.
- **Documented.** `npu-identity` is described in `docs/link/mindlink.md` and its Russian version, with the board read of the same day.

**Tests:** `tests/a733_npu_host.rs` (8 tests).

**Still to do:** the merge of main after round 243, and the landing request posted again then.

**Part B** is agreed in shape: SLOT_DEV0 only after part A's steps, SPI 65 through `PLATFORM_NODE_IRQ`, an uncached pool below 4 GiB never reused before the DMA is shown stopped, and variant (b). It waits for the service to be numbered. The bench branch shows it with a 20 KiB pool.
