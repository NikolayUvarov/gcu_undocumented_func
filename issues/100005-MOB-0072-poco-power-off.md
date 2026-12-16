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

## Progress, 2026-12-16

The camera caught the menu shutdown of release 21 with USB attached, a dark panel and the boot logo eight seconds later. USB enumerated again. On the same phone in diagnostic U-Boot, SID 0 had type/subtype 01/04, PS_HOLD 01/80, separate Power 08/80, combination 01/80. These are boot readings, not a trace of firmware executing SYSTEM_OFF. The frost [action definitions](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/include/dt-bindings/input/qcom,qpnp-power-on.h) identify warm reset, DVDD hard reset and shutdown (04). The [PON driver](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c) describes disabling the action before changing it. The trial checks the hardware, keeps the recovery chord, waits for key release on software shutdown, verifies the action and refuses on failure. Hardware acceptance remains open.
