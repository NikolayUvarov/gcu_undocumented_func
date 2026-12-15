# 100005-MOB-0063 — POCO C40 autonomous boot from the enrolled microSD

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** physical Volume Down recovery check · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-9.3, MC-12.1, MC-12.3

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

### Handset after enrollment (2026-12-15 UTC)

Using the opt-in SD profile at a61c5d80f and the init check at f509d3d43, the handset checked its private state and returned to stock fastboot after the one-time setup. At 18:21:52 the operator requested a normal reboot. No PC supplied a loader, fresh seed or time to that boot. The displayed loader check and renewal succeeded. The ring from release 7 (d5dfc0f6f on the integration bench) shows the PMIC clock, slot B on trial, acceptance at 7.442 s and confirmed sequence 18 on disk. Effector received the final reply at 18:22:52.

The server then sent signed test release 8 (391d2beb7), which restarted into A by itself. The PC's relay stopped on disconnect at 18:27:27 and stayed off. The phone ran wm. After 600 s without an accepted heartbeat the phone rebooted by itself and the loader selected B again. No boot command or setup data came from the host during either restart. The operator restored the USB relay after seeing the new boot. At 18:38:41 the server received `fell-back` with version 7 B running and a refusal for 8 A. The matching ring recorded the 600 s network timeout and no kernel fault. This exercises an unhealthy trial and two self-restarts on a cable-connected phone. It does not test a flat battery, an unplugged cold start or wireless access.

The first B ring read 18:22:38 UTC at 26.737 s. The server timestamp for its initial accepted heartbeat at 7.442 s was 18:22:27.7 UTC. The second B ring read 18:38:32 at 29.252 s and the server received the fallback acknowledgement near 18:38:41. The PMIC estimate lagged by about 8–9 s on both runs, including time from sampling before EFI to starting the RTC. This volatile clock has no attestation or power-loss guarantee. Check the physical Volume Down escape separately before closure.

## Related

[SD trials](../issues-done/100005-MOB-0061-poco-sd-trial.done) · [Trial accounting](../issues-done/100005-MOB-0056-poco-trial.done) · [Live entropy](../issues-done/100005-MOB-0049-poco-boot-seed.done)
