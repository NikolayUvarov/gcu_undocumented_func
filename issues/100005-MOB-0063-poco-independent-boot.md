# 100005-MOB-0063 — POCO C40 autonomous boot from the enrolled microSD

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** matching init and physical recovery tests · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

The wired SD bench returns to stock fastboot on every restart. The host supplies the loader digest, entropy and time again. A remote trial cannot restart into the previous slot by itself.

## Plan

- Keep the existing read-only and SD trial builds. Add an explicit build for the dedicated card with the SHA-256 of its root EFI loader pinned in U-Boot.
- Keep stock fastboot on Volume Down and a local recovery path to the vendor ramdisk. Bind one-time enrollment to the loader. Rotate the private seed and check the write before each handoff.
- Calibrate the PMIC seconds against bench UTC if the counter runs. Report no time on a failed check. Tell init about an independent start only on the checked path.

## Acceptance criteria

- Preserve both existing binary pins. Reject a wrong loader, repeated enrollment, corrupt state and failed renewal. Check the counter logic around rollover and reset.
- On this POCO check initial enrollment, two starts without a new host handoff, Volume Down recovery, a local restart and a failed signed trial with fallback. Verify the clock against independent UTC and record its limitations.
- Keep network and wireless evidence separate. A local start alone cannot establish an autonomous update.

## Progress

On 2026-12-15 the operator read PM6125 SID 0 on the POCO under the previous SD trial U-Boot. Register 0x6046 was 0x80. At 18:03:07 UTC the raw seconds were 0x02b9e9b5 and at 18:03:10 UTC they were 0x02b9e9b8, with the low byte rechecked. These are counter values. The host model uses both readings to check calibration. Persistence across a reset remains to be measured.

At `e34cf3453` all three U-Boot profiles built with their pins. The 31 host tests and the SD autoboot and WCN handoff checks passed. The generated frost DTB exercised both the USB-ready and the local-only paths. A separate host check with the init parser from `f509d3d43` accepted the handoff for A and B and rejected ROOT. A simulated fastboot session exercised the enrollment wrapper through the return to stock fastboot. Physical enrollment, restart and fallback still need separate results. The [first-start procedure](../tools/jr510_uboot/README.md#enrolled-microsd-boot-on-the-poco-c40-100005-mob-0063) includes recovery and relay checks.

## Related

[SD trials](../issues-done/100005-MOB-0061-poco-sd-trial.done) · [Trial accounting](100005-MOB-0056-poco-trial.md) · [Live entropy](../issues-done/100005-MOB-0049-poco-boot-seed.done)
