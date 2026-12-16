# 100005-MOB-0072 — POCO C40 stays off after shutdown

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [KRN](requests-KRN.md#poco-power-off-mob-2026-12-16) and [APP](requests-APP.md#poco-power-off-mob-2026-12-16) review · **Roadmap:** H / 100005 · **Constitution:** MC-2.4, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

The owner reports a return to the desktop after selecting shutdown and after holding Power for about ten seconds. The first action reaches PSCI SYSTEM_OFF without preparing PM6125 PS_HOLD. The second can reach the independent PMIC key reset. Short Power only controls brightness.

## Plan

Check the PMIC configuration before shutdown. Keep the arbiter in spmi_pmic. Route shutdown through an authorized operator and init while the arbiter still serves. Distinguish an intentional restart and preserve the emergency recovery path. Prefer the local cable and record any fallback.

## Acceptance criteria

- [ ] On the enrolled phone, menu, shell shutdown, poweroff and reboot --off including force prepare shutdown. On failure refuse without requesting reset.
- [ ] Test long Power separately, including release and the Power plus Volume Down recovery path. Keep the two-second menu and short screen toggle.
- [ ] Observe the handset with and without external power. Check for a new boot, verify deliberate power-on and reboot, and separate stock charger behaviour from MIND.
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

The next frost trial reads the Gen2 PMIC reason latches, then suppresses CBLPWR and USB insertion wake only. Preserve the physical Power wake bit and refuse to change the mask unless Power remains enabled. Read the value back before committing an action. Roll the wake byte back on error. The initial diagnostic read was e4, so only CBLPWR needs clearing on this handset. No charger configuration or permanent fuse is written. See Xiaomi's [trigger definitions](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/include/linux/input/qpnp-power-on.h) and [enable register](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c#L850-L875). Verify both shutdown paths and a deliberate manual start before closing.
