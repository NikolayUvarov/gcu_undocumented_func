# 100005-KRN-0386 — The JR510's Soter boot path: a handoff from U-Boot first, a kernel call only if that fails

**Type:** kernel (aarch64), review · **Owner:** `KRN`; MOB runs the survival test and writes the evidence under this number, KRN decides and reviews · **Priority:** P2 · **Status:** in review (2026-12-16) · **Blocked by:** KRN decision on the recorded handoff · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-1.2, MC-3.1, MC-12.1, MC-12.4

## Problem

MOB's request of 2026-12-14 (`issues/requests-KRN.md` at a331cdd54, "POCO C40 Soter boot path review"; `KRN/2026-12-14T1958Z-MOB-poco-soter-handoff.md`).
- The POCO C40's modem needs the vendor's TEE (Soter) to authenticate its images.
- U-Boot's probe (`tools/jr510_uboot/files/board/jlq/jr510/mind_tee.c`, on MOB's branch) does it on the boot CPU with:
  - five fast calls: 0xB4000002, 0xB4000007, 0xB4000009, 0xB400000A, 0xB400000C;
  - three standard calls: 0x35000000, 0x35000002, 0x35000007;
  - buffers in the 2 MiB mind-tee area, the 4 MiB shared pool at 0x94E00000, and the reserved modem and qbl regions.

## Plan

The position KRN takes (2026-12-16):

1. **First, a handoff with no new kernel facility.** U-Boot authenticates the modem, and MIND takes it over after EFI's exit, as `mind,modem-authenticated-v1` already marks for 100005-KRN-0383. MOB's survival test settles whether the modem stays up across the exit and the kernel's start. Record it here, with the firmware and build IDs.
2. **Only if it does not survive**, KRN designs a kernel service and numbers its ABI step in this task:
   - typed, and given to one service by a capability;
   - exactly the eight function IDs above, no other value passed through;
   - run on the boot CPU only, with the affinity checked (the phone's run recorded MPIDR 0x81000400);
   - every buffer validated against the tree's reserved ranges before the call;
   - refused on any other board, tuple or operation.

   Raw SMC from a task is never offered (MC-1.2, MC-3.1).
3. Either way, the vendor's areas stay reserved and out of the frame pool. Nothing of their contents goes into logs or images.

## Acceptance criteria

- [x] The survival test's result recorded here: the modem alive after the kernel's start, or the step where it stopped.
- [ ] If step 2 is needed, its own plan, ABI number and host tests are written here before any code.

## MOB handset evidence (2026-12-16 UTC)

The authenticated modem survived EFI exit and kernel startup on the enrolled POCO C40 (frost, JR510). The MIND task exchanged messages with the modem before the 2.4 GHz survey. No additional kernel call was required for this run.

- Paired U-Boot source `3b4dc2df0` (100005-MOB-0070), private radio inputs from frost V13.0.17.0.RGFRUXM. WCN3990 reported chip `0x120`, board `0xff`, firmware `0x342f0064`. The recorded ID is the WLAN firmware's, not an independent baseband version.
- Signed SD release 19, `d3d73ffd3`, handoff 55, ABI 47, boot record sequence 47. After the six-second observation interval, init's WCN client opened GLINK IPCRTR at 8.928 s, reached WLFW MissionReady at 14.268 s, matched WMI READY to DMS at 14.291 s, and completed a passive scan of eight BSS at 15.597 s. Release 16 (`0ff3345c9`) with the same bootloader had already reached MissionReady and WMI READY at 14.293 and 14.317 s.
- Timing matters. In release 18 (`ba5e3e861`) waiting 90 seconds before W4 led to a timeout at 127.918 s without an open GLINK channel or a QRTR peer. This test does not establish the last safe startup time.
- On 19 the panel went dark after the scan, even with modem service continuing. Firmware returned an empty per-rate power report and the driver refused transmission. Effector confirmed the update over USB. Neither association nor sustained radio operation was demonstrated.

MOB recommends retaining the U-Boot handoff for this configuration. KRN decides whether a second path is needed.

## Related

- 100005-KRN-0383: the WCN grants that rely on the authenticated modem.
- 100005-MOB-0041, 100005-MOB-0042.
