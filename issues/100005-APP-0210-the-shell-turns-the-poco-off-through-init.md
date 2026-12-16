# 100005-APP-0210 — The shell turns the POCO C40 off through init, the PMIC prepared first

**Type:** tools (`shell/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** KRN: init 1.17's `phone-off`, from MOB's bench (`requests-KRN.md`, "POCO power off"); DRV: the prepare-only `pmic.wit` 1.2 client · **Asked by:** MOB, for the maintainer's report ([100005-MOB-0072](100005-MOB-0072-poco-power-off.md); `requests-APP.md`, "POCO power off", 2026-12-16) · **Roadmap:** 100005 · **Constitution:** MC-2.4, MC-3.1, MC-3.8, MC-12.3, MC-12.4

## Problem

On POCO release 21, turning the phone off from `wm`'s System>Turn off, or with the shell's `poweroff`, ends in PSCI SYSTEM_OFF while the PM6125's PS_HOLD is still set for a warm reset. The phone comes back to the logo about eight seconds later.

MOB's bench (`codex/100005-MOB-0072-poco-poweroff`, e2c349074) takes the shell's power off on frost through a new request of init's, `phone-off`. init has the PMIC prepare the power off before any service stops. That bench changes `shell/src/power.rs`, which is APP's. This task makes the shell's part production code.

## Plan

1. **The route.** When init names the platform to the shell, `poweroff`, `shutdown` and `reboot --off` ask init's `phone-off` and nothing else:
   - with or without `-f`, which skips the services' stop as elsewhere;
   - `wm`'s System>Turn off passes `poweroff` to the shell, which asks Y/N in its window as today, so it takes the same route with no change in `wm`;
   - `reboot` without `--off` stays a restart.
2. **Nothing else after a refusal.** A refusal never falls back to SYSTEM_OFF or a reset: the phone stays on, and the shell says why in words, as its other power messages do:
   - no PMIC service on this phone;
   - the PMIC did not confirm;
   - only the operator's shell may turn the phone off;
   - init did not answer in time.
3. **The Power key.** On the key menu's route, the confirming message tells a person holding Power to let it go, before the PMIC's own long-press reset can act. A person who confirmed by touch is not told to release a key they never pressed.
4. **What the shell includes.** The token init gives is a word of its own, not the PMIC's whole table of grants.

## Decisions with MOB

The review is `MOB/2026-12-16T1319Z-APP-review-of-the-shells-power-off-on-the-poco-bench.md` on `internal-dev-messages`. MOB answered in `APP/2026-12-16T1326Z-MOB-frost-shutdown-review-answers.md`:

- **No answer in time.** The shell says that init did not answer in time, and that whether the phone turns off is unknown: the services may already be stopping after the PMIC agreed.
- **frost's DSI without its SPMI.** The word is given there too, on purpose. The shell refuses then, `-f` included, and says why, since a bare SYSTEM_OFF can reset this board.
- **The release hint.** It shows only on the key menu's route (`shell/src/keymenuctl.rs`): a two-second hold of Power gives Menu, and `Menu::press` returns Shutdown on a hold after its question, with the key perhaps still down. A touch on `wm`'s menu or on Y/N gets no hint.
- **The word.** It is a common string of its own, with no PMIC grants in the shell.

## Acceptance criteria

- **Host tests:** the words for each answer of `phone-off`, and the choice of route by the arguments init gave, as plain functions with no system.
- **QEMU:** the aarch64 checks of MOB's bench pass on this code: `shutdown`, `poweroff -f` and `reboot --off`. The x86 shell suite passes unchanged.
- **The phone:** MOB's run, from the menu, the shell and `-f`, with and without USB power. The look and the hold tests are MOB's and the maintainer's.

## Related

- [100005-MOB-0072](100005-MOB-0072-poco-power-off.md): the PMIC's part, init's and the phone's.
- [000-APP-0065](../issues-done/000-APP-0065-poweroff-shutdown-and-turn-off-in-wm.done): `poweroff`, `shutdown` and Turn off in `wm`'s menu.
