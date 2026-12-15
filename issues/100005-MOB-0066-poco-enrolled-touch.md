# 100005-MOB-0066 — POCO C40 touch on an enrolled microSD

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** physical panel and restart checks · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The autonomous SD image lacks SSI1 and GPIO setup for the BOE Novatek panel. Reimaging the personalized card would replace its private state.

## Plan

- Bring only the SPI, panel and GPIO handoff from 100005-MOB-0043 to a dedicated build based on MOB-0063. Preserve the existing pins, USB link and independent restart.
- On the already enrolled card install only the two verified Novatek files through an explicit one-time USB operation. Never transfer the card, its seed or an image. Verify both files before enabling touch.
- Keep physical fastboot recovery and local or wired boot without touch.

## Acceptance criteria

- Exercise the exact sizes, digests, permitted paths, readback, rejection of wrong inputs and the compiled DTB with both the original and the updated device parser.
- Verify the LV firmware and touch input on the real handset with the reviewed init. Check subsequent independent start, software restart and return to stock fastboot.

## Related

[Enrolled SD](../issues-done/100005-MOB-0063-poco-independent-boot.done) · 100005-MOB-0043 · 100005-DRV-0145

## Progress

- The [opt-in profile](../tools/jr510_uboot/README.md#enrolled-sd-with-boe-touch-100005-mob-0066)
  built in 69c0649f9 with the previous EFI pin. A separate rebuild of the
  original MOB-0063 profile retained its U-Boot and Android image digests.
- At 7ad11b029 all 36 host tests under tools/jr510_uboot passed. This includes
  simulated USB handover from stock with an empty serialno, multiple-device
  refusal, wrong size, failed reads and writes, stale card state and two
  firmware pins. The mock FAT installer passed ASan and UBSan.
- The compiled frost DTB passed check-sd-autoboot.sh. A separate host check
  applied touch_tree at 80 MHz to that DTB and used the JR510 node parser of
  58eded294. It saw SSI1, GPIO and the panel clock on USB and local starts.

- On 2026-12-15 at 19:09 UTC the bench operator reported a successful
  transfer and `continue` with this profile after accepting the JR510
  device label `Android Fastboot` in a private host helper. Stock used
  `fastboot` and an empty serialno variable. The operator also reported
  physical Volume Down recovery to frost, slot A. The input correction
  is now in 9b573e311 with both device labels covered by synthetic tests.
  The same single USB serial is still required before and after reset.
  This test did not validate the corrected wrapper end to end or confirm
  physical touch input and independent restart.
