# 100005-MOB-0072 — POCO C40 stays off after shutdown

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [100005-KRN-0401](100005-KRN-0401-init-turns-the-poco-off-through-its-pmics-prepare-step.md), handset recovery chord, APP follow-up 100005-APP-0210 · **Roadmap:** H / 100005 · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

The owner reports a return to the desktop after selecting shutdown and after holding Power for about ten seconds. The first action reaches PSCI SYSTEM_OFF without preparing PM6125 PS_HOLD. The second can reach the independent PMIC key reset. Short Power only controls brightness.

## Plan

Check the PMIC configuration before shutdown. Keep the arbiter in spmi_pmic. Route shutdown through an authorized operator and init while the arbiter still serves. Distinguish an intentional restart and preserve the emergency recovery path. Prefer the local cable and record any fallback.

## Acceptance criteria

- [ ] On the enrolled phone, menu, shell shutdown, poweroff and reboot --off including force prepare shutdown. On failure refuse without requesting reset.
- [ ] Test long Power separately, including release and the Power plus Volume Down recovery path. Keep the two-second menu and short screen toggle.
- [x] Observe the handset with and without external power. Check for a new boot, verify deliberate power-on and reboot, and separate stock charger behaviour from MIND.
- [ ] Verify denied clients, failures, original register bits, unaffected boards and independent slot recovery.

## Related

[PMIC](100005-MOB-0030-poco-c40-pmic-service.md), [desktop](100005-MOB-0071-poco-screen-sleep-and-touch.md), [Xiaomi frost driver](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/jlq-poweroff.c).

## Hardware and test record, 2026-12-16

- On release 21 after confirming shutdown with USB attached, the camera recorded a dark panel followed by the logo about eight seconds later. The USB interface returned. Diagnostic U-Boot on this phone read SID 0 type/subtype 01/04, PS_HOLD 01/80, Power alone 08/80 and Power with Volume Down 01/80. See the [frost action definitions](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/include/dt-bindings/input/qcom,qpnp-power-on.h).
- The review branch `codex/100005-MOB-0072-poco-poweroff` at e2c349074 was merged into fast-test at 7809aad1d. Review request 6904ad1c0 is on internal-dev-messages. The implementation is pending review.
- The branch built for aarch64. The 15 PMIC model tests, 39 JR510 tool tests, IDL checks, aarch64 normal suite on 4 CPUs and separate aarch64 QEMU checks for shutdown, poweroff -f and reboot --off passed. QEMU does not exercise the PM6125.
- Release 25 was written through USB to the cable source on the dedicated card, read back and applied by release 21. The paired autonomous boot image was restored before starting the phone. The Effector server accepted the heartbeat over the wired relay. The on-disk record at sequence 56 confirmed B with fallback A. The driver read back Power action 04 and PS_HOLD 01 on startup. The latter must change only on shutdown. The camera showed the desktop with the aquarium and keyboard control. See the [heartbeat follow-up](requests-EFF.md#poco-c40-update-heartbeat-while-receiving-and-staging-mob-2026-12-15).

### Bench implementation

The boot readings are not a trace of firmware executing SYSTEM_OFF. The frost [PON driver](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c) describes disabling the action before changing it. The trial checks the hardware, keeps the recovery chord, waits for key release on software shutdown, verifies the action and refuses on failure. Hardware acceptance remains open.

### Cable wake follow-up

On release 25 the attached shutdown still returned to MIND. USB closed at 13:11:29 UTC and enumerated again at 13:12:14. The camera saw boot text and the desktop. On battery the same menu action left the panel dark for over 100 seconds. Inserting USB alone brought the logo and then the desktop back. The driver had read back Power action 04 at boot. This is separate from a measured long press.

Release 26 reads the Gen2 PMIC reason latches, then suppresses CBLPWR and USB insertion wake only. Preserve the physical Power wake bit and refuse to change the mask unless Power remains enabled. Read the value back before committing an action. Roll the wake byte back on error. The initial diagnostic read was e4, so only CBLPWR needs clearing on this handset. No charger configuration or permanent fuse is written. See Xiaomi's [trigger definitions](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/include/linux/input/qpnp-power-on.h) and [enable register](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c#L850-L875). Verify both shutdown paths and a deliberate manual start before closing.

### Release 26, 2026-12-16

- The bench branch at eda820d3d reached fast-test at e464ec998 before the tests. The cable source on the test card was read back in full. The paired autonomous loader was restored before boot. The first contact over the USB relay was accepted 17 seconds after ready. Slot A, version 26, was confirmed on disk at sequence 59 with B available as fallback.
- At this update boot, before user shutdown, PON was 41, WARM 00, POFF 02 and SEQ 80 (hex). The trigger byte changed from e4 to a4. Power remained enabled, single-key action read back 04 and PS_HOLD was still 01 at startup. These readings describe the update boot only.
- On the branch, 378 host tests including 16 PMIC tests passed. The JR510 tools, IDL checks, four-CPU aarch64 QEMU normal suite, separate shutdown, poweroff -f and reboot --off checks passed. The lifecycle check passed with the services suite's RTC restart fixture. An earlier standalone run on release 25 omitted that step and failed its RTC PID check. Generic QEMU does not exercise the phone's power circuit.
- APP reviewed the shell route on e2c349074 and proposed wording and release guidance in 100005-APP-0210 (messages 99c5aae35 and fb7beecdf). The release hint is for a held physical key only. KRN and DRV review is pending. The bench code is not on main.

### Two different failures on release 26

- At uptime 103.111 s the hardware menu selected shutdown. The PMIC release check timed out at 105.633 s. Init declined before stopping services. The shell had discarded the return target for the background desktop. The operator saw only the console and repeated shutdown. This case needs a release-aware confirmation and a return to the same desktop on explicit refusal. Do not retry on an ambiguous IPC failure.
- The second menu attempt disconnected USB at 13:33:27 UTC. The camera saw a new logo. USB returned at 13:34:10. The new boot of the same A slot reported PON 40 (external supply), POFF 02 (PS_HOLD), WARM 00 and SEQ 80. The trigger byte was e4 again before initialization. Changing it to a4 at runtime did not keep this phone off on USB. These observations do not locate the stage at which it changed back.
- The operator held Power alone until the display went dark. The relay ended at 13:43:55. USB came back at 13:44:40. This time POFF was 80 (Power), PON c0 (Power and cable), WARM 00 and SEQ 80. The order of the two wake inputs is unknown. See the vendor [reason table](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c#L254-L276).

### Release 27, 2026-12-16

- On the bench at 5a2ee4d86 the initial hold still opens the hardware menu at two seconds. The tap selects. The confirming hold now waits for two stable released samples. The PMIC release check still applies. A definite refusal may restore the immediately interrupted live desktop on its own console. A lost answer never triggers a second command. See the review follow-up 4f158a9fa.
- The branch was merged to fast-test at d1a508339 before tests on the branch. All 381 Rust host tests passed, including confirmation across the old timeout, a bounced release, a read failure, a short press, and the explicit versus ambiguous reply cases. The 33 WCN library tests, 39 JR510 tools tests, IDL verification and 13 tests, aarch64 QEMU normal on four CPUs, lifecycle with the RTC restart fixture, shutdown, poweroff -f and reboot --off passed.
- Local USB, all 162 files checked on the card. The paired boot image was restored at 14:07:30 UTC. Release 27 started wm and the server accepted the heartbeat five seconds after ready. The disk record at sequence 62 confirmed B with fallback A. No change to the PMIC wake mask since release 26.

### Confirmation with the cable in, 2026-12-16

- The operator was asked to hold for five seconds on the final confirmation, release and leave USB connected. The USB relay stopped at 14:36:03 UTC. The camera recorded the startup logo, boot text and desktop. USB enumerated at 14:36:49. The same confirmed B 27 reported PON 40, WARM 00, POFF 02, SEQ 80 and triggers e4 before the driver. This run reached PS_HOLD and woke on external power. The duration and count of presses were not measured.
- APP reviewed the menu at 96cfee004 on internal-dev-messages. KRN reviewed the route at 1bf4cfa0d and delegated [100005-KRN-0401](100005-KRN-0401-init-turns-the-poco-off-through-its-pmics-prepare-step.md). The production name is `power-off`. The shell work remains in 100005-APP-0210.
- The owner clarified the target. A powered-down handset on battery stays off. If the hardware starts from external power, show battery charge without launching the desktop. On the paired BOE profile, handle this before touching the card. A tap shows the reading again. A deliberate fresh hold starts MIND. On stable removal, ask for shutdown. Preserve recovery, restart and trial boot. Verify charge display, idle, unplug and manual startup separately on the handset. A charger screen is not evidence of electrical power-off.

### Paired cable screen on the BOE handset

- Bench code ecf7f8c7d was merged to fast-test at 2daa89656. The original paired loader was reproduced byte for byte before changing it. Two clean builds produced the same new unbound template. All 45 JR510 host tests passed, including the cable and gauge model. The paired device-tree checks passed. See [the board evidence](../docs/boards/poco-c40-external-power.md).
- The new loader was written locally to boot_a. The card remains on B 27. A normal restart returned to wm and Effector. A menu shutdown with USB attached produced a 69 percent battery reading followed by a dark display. The boot firmware still starts on external power. This is a screen in the loader before a card session. It makes no change to charging limits. The test says nothing about SoC suspend or electrical power draw.
- A tap lit the gauge again. On unplug and reconnect the logo was followed by 69 percent and blanking. The desktop and wired agent stayed down. See the dated frames in the board note. The production init call in 100005-KRN-0401 is a separate build.
- A fresh two to three second press and release started B 27 from the blank gauge. The wired agent returned a new log. Holding Power until blanking on USB showed a logo and 70 percent, then blanked with no desktop. On battery, both a long hold and the menu left the screen dark for over 110 seconds each. The operator confirmed a deliberate battery start and menu shutdown on the first attempt. These results cover the installed paired loader with B 27 only. Recovery, forced shell commands, PMIC review and production integration remain open.
- Round 243 and the phone branches were brought together in fast-test at af1ab95c9. Use e38413cec or later for transfers. Two new tests cover Live volume flags and card installer isolation. See the board note for the initial failure and the retest on be51378a7 and 6744b8d42.

## DRV review, 2026-12-30

DRV accepted review of 4074913d4 in fa7ce12d4. This follow-up addresses
all four requests in the service and its host model. The cable mask is
preserved, a held key defers arming, a lost reply to init triggers
restoration, and timer and failed-prepare registers are logged. See
[the bench notes](../docs/boards/poco-c40-external-power.md).
Recovery with both keys and repeat handset checks remain open.
