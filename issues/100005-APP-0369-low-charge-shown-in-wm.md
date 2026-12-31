# 100005-APP-0369 — `wm` says when the battery is nearly empty

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-31) · **Blocked by:** — (`battery.wit` 1.1's `sample`, [100005-PRT-0026](100005-PRT-0026-a-battery-sample-with-its-unknowns.md), is in `main` since round 263) · **Asked by:** MOB, for [100005-MOB-0099](100005-MOB-0099-poco-low-charge.md) · **Roadmap:** H / 100002, 100005 · **Constitution:** MC-3.1, MC-12.3

## Problem

The POCO C40 ran flat without a word on its screen. `wm` shows the charge in the top bar and, when chosen, on the background, in the same way at 80 % and at 4 %. On a machine whose battery could not be read the background says NO BATTERY.

## Plan

MOB asked for warnings at 10 % and 5 % and a countdown at 3 % that can be cancelled. The turning off itself is decided elsewhere, by a small service and `init` ([100005-KRN-0459](100005-KRN-0459-a-phone-turned-off-on-low-charge.md)), and works without `wm`. So `wm` shows what it can read, and promises nothing.

1. **One source:** `sample` alone, for the top bar, the background and the warning, a few seconds apart at the most.
2. **A warning** at 10 %, 5 % and 3 %, each said once as the charge falls, while the supply is not `external`. `unknown` counts as a battery, as for `init`.
3. **No countdown.** `wm` is not told when the machine will be turned off, or whether. At 3 % the warning says that the machine may turn itself off.
4. **It goes away** when the supply becomes external, when the charge has risen above the step, and when there is no reading any more.
5. **Where:** within the safe area ([100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md)), clear of the camera's cutout, the compositor's marks and the on-screen keyboard. A press or a finger puts it away until the next step.
6. **No reading is not "no battery":** NO BATTERY only for the error `no-battery`. For `unavailable` nothing is shown.
7. `wm` gets no client that could turn the machine off.

## Acceptance criteria

- [x] Host tests: each step said once while the charge falls, readings that jump over a step, an external and an unknown supply, a rise, a reading that is lost and comes back, the same reading asked twice.
- [x] In QEMU with a stand-in for the battery service: the warning at each step on 1280×800 and on 720×1650 with insets, put away by a press, gone with an external supply.
- [x] The background's line and the top bar with `unavailable`.
- [ ] On the POCO C40, by MOB.

## Progress (2026-12-31)

**For the user:**

- At 10, 5 and 3 % `wm` puts a red box over everything on the first screen: how much of the battery is left, for how long where the service knows it, and to plug the charger in. At 3 % it adds that the machine may turn itself off.
- A press or a tap on it, or Alt+B, puts it away until the next step. It goes by itself with a charger, and once the charge has risen more than 2 % above it.
- Without a reading nothing is said, and the top bar and the background show no battery. `NO BATTERY` on the background stands for a machine that says it has none.

**In the program:** `wm/src/charge.rs` holds the one reading (`Unread`, `Missing`, `Read`) and the steps said, without system calls.

**Tested here** (2026-12-31, x86-64, QEMU without KVM on 4 CPUs): `low_battery_check` in the suite `tablet`, with `tests/charge_stub` in the battery service's place, on 1280 by 800 at 100 % and on 720 by 1650 at 200 % in touch mode with a safe area.

- Said at 10, 5 and 3 %, not twice at one step, and once when the charge jumped over a step.
- Put away by a press and by Alt+B, gone with a supply from outside and with a lost reading, and the top bar's item with it.
- Over a program that has the whole screen, whose picture was the same dot by dot afterwards.

`tests/wm_host.rs` 102 passed, with the background's line for each kind of reading.

**Left:** the look on the POCO C40, `MOB`'s.

## Related

[100005-MOB-0076](100005-MOB-0076-poco-status.md) · [100005-APP-0205](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md)
