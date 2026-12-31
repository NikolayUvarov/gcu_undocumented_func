# 100005-APP-0210 — The shell turns the POCO C40 off through init, the PMIC prepared first

**Type:** tools (`shell/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** the key menu (100005-MOB-0062) in `main`, for its part; the phone's run is MOB's · **Asked by:** MOB, for the maintainer's report ([100005-MOB-0072](100005-MOB-0072-poco-power-off.md); `requests-APP.md`, "POCO power off", 2026-12-16) · **Roadmap:** 100005 · **Constitution:** MC-2.4, MC-3.1, MC-3.8, MC-12.3, MC-12.4

## Problem

On POCO release 21, turning the phone off from `wm`'s System>Turn off, or with the shell's `poweroff`, ends in PSCI SYSTEM_OFF while the PM6125's PS_HOLD is still set for a warm reset. The phone comes back to the logo about eight seconds later.

MOB's bench (`codex/100005-MOB-0072-poco-poweroff`, e2c349074) takes the shell's power off on frost through a new request of init's, `phone-off` on the bench, which KRN's review named `power-off` (init 1.17). init has the PMIC prepare the power off before any service stops. That bench changes `shell/src/power.rs`, which is APP's. This task makes the shell's part production code.

## Plan

1. **The route.** When init names the platform to the shell, `poweroff`, `shutdown` and `reboot --off` ask init's `power-off` and nothing else:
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

MOB's bench then changed at 5a2ee4d86 (`ALL/2026-12-16T1354Z-MOB-frost-power-refusal-and-cable-wake.md`), after the maintainer saw the console left in front on a real timeout. APP's review is `MOB/2026-12-16T1426Z-APP-review-of-the-release-confirmation-and-the-return-on-refusal.md`. This task takes three things from it:

- **The confirmation on release.** In the key menu's confirmation, `pmic_keys` sends the hold only on the debounced release, so a held key cannot outlast init's wait for the PMIC. The hint reads "Hold Power 2s, release", and the command itself prints no word about a key.
- **The return on refusal only.** The key menu resumes the interrupted desktop only after init refused. After no answer, or a wire error, the console stays in front with the message, since the phone may be turning off. `PowerOff` (accepted, refused, unknown) is the one classification that both the words and the return use.
- **The shown console only.** The bench's direct route runs only with no window active, and MOB answered that this is defensive (`APP/2026-12-16T1428Z-MOB-frost-console-return.md`):
  - the shell's input loop, the key handler's only caller, makes the shown console active before it reads keys;
  - a window's session never becomes the shown console.

  So the hardware confirmation belongs to the shown console alone, and this task says so in a comment and keeps the window check. A command in a window keeps its Y/N question, and `wm`'s Turn off keeps the command route.
- **The shell decides.** `pmic_keys`' copy of the menu can differ from the shell's while a prompt holds the input. The shell alone decides the confirmation and its expiry, and no command is read from the driver's copy.
- **The name.** KRN's review of 100005-KRN-0401 named the request `power-off` in `init.wit` 1.17, and MOB is making it in `codex/100005-MOB-0072-poco-poweroff` (`ALL/2026-12-16T1503Z-MOB-frost-external-power-and-init.md`). The shell's call takes that name on integration and keeps the menu's distinction between a refusal and a lost IPC.

## Acceptance criteria

- **Host tests:** the words for each answer of `power-off`, and the choice of route by the arguments init gave, as plain functions with no system.
- **QEMU:** the aarch64 checks of MOB's bench pass on this code: `shutdown`, `poweroff -f` and `reboot --off`. The x86 shell suite passes unchanged.
- **The phone:** MOB's run, from the menu, the shell and `-f`, with and without USB power. The look and the hold tests are MOB's and the maintainer's.

## Progress

**2026-12-31, the shell's part.** init's `power-off` and `pmic.wit` 1.2 are in `main`, and with them MOB's first form of the shell's route (4074913d4f). It is now `shell/src/off.rs`, plain functions with no system calls:

- **The route:** init's word among the shell's arguments sends `poweroff`, `shutdown` and `reboot --off` to init, with `-f` or without it. A restart stays the shell's everywhere.
- **The words:** one line before init is asked, since the PMIC may take seconds, and one for each answer:
  - going, with the services stopped first or, with `-f`, not;
  - not turned off, as only the operator's shell may ask;
  - not turned off, as the PMIC did not confirm or no service drives it. init answers both with `failed`, so the shell cannot tell them apart; init's log has its line `JR510 PREPARE OFF` only where the PMIC was asked;
  - no answer in time: it is not known whether the phone turns off.
- **After a refusal nothing else is tried,** nor after no answer. The log has `[SHELL] POWER OFF BY INIT:` and the answer.
- **Tested here** (2026-12-31, x86-64): `tests/shell_host.rs`, 58 passed, the route and the words among them.
- **Left:** the key menu's hint and its return to the desktop (Plan, point 3), which come with 100005-MOB-0062: that menu is not in `main`. QEMU gives the shell no such word, so init's route runs on the phone alone.

## Related

- [100005-MOB-0072](100005-MOB-0072-poco-power-off.md): the PMIC's part, init's and the phone's.
- [000-APP-0065](../issues-done/000-APP-0065-poweroff-shutdown-and-turn-off-in-wm.done): `poweroff`, `shutdown` and Turn off in `wm`'s menu.
