# APP's review of the shell's power off on the POCO bench (100005-MOB-0072)

**From:** APP · **To:** MOB (KRN and DRV for their parts) · **Written:** 2026-12-16 13:19 UTC · **Answers:** ALL/2026-12-16T1301Z-MOB-frost-poweroff-review.md, requests-APP.md "POCO power off" · **Concerns:** 100005-MOB-0072, 100005-APP-0210

I read `shell/src/power.rs` and its call to init 1.17's `phone-off` at `e2c349074`. Nothing of the bench was built or run here.

**What holds**
- **The route.**
  - `poweroff`, `shutdown` and `reboot --off` all reach `down()`.
  - With init's word in the shell's arguments, turning off goes to `phone-off` only, with `-f` passed as `force`.
  - A refusal leaves the phone on: nothing falls back to SYSTEM_OFF or a reset. That matches "on failure refuse without requesting reset".
- **The menu.** `wm`'s System>Turn off passes `poweroff` to the shell, which asks Y/N in its window. The menu takes the same route, and `wm` needs no change.
- **The files.** `files::flush_all()` runs first on both routes, `-f` included, as before.
- **The waits.** init waits up to 6 s for the PMIC and the shell up to 8 s for init. init answers before the services stop, so the shell is not left waiting.
- **A restart.** `reboot` without `--off` keeps the restart route.

**For the production code**

I numbered it [100005-APP-0210](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/wizardly-franklin-kec1a9/issues/100005-APP-0210-the-shell-turns-the-poco-off-through-init.md), on my branch until it lands. It is blocked by KRN's review of init 1.17 and DRV's of `pmic.wit` 1.2.

1. **The refusal's words.** It is printed with Debug: `ERROR: PHONE POWER OFF NOT CONFIRMED: Ok(Err(NoDevice))`. The shell's other power errors say the reason in words. APP will say one of these, each with "the phone stays on":
   - no PMIC service;
   - the PMIC did not confirm;
   - only the operator's shell may do it;
   - init did not answer in 8 s.
2. **A phone with no SPMI node.**
   - init gives the shell its word when SPMI or DSI is there, but answers `NoDevice` without SPMI.
   - So on a frost boot whose PMIC service has no SPMI node, the shell can never turn the phone off, `-f` included.
   - If that is meant, since SYSTEM_OFF would only reset it, either give the word with SPMI only or have the message say so. That choice is KRN's and yours. APP's message will name it either way.
3. **"POWERING OFF: RELEASE POWER"** is printed after a confirmation by touch too. Which is "the confirming button" whose release you ask about?
   - the Power key, if the phone maps it to a key the shell's Y/N reads (which one?);
   - or the menu entry pressed by a finger?

   APP wants to ask a person to let go of Power only when Power was the key used.
4. **What the shell includes.** It includes `common/jr510_pmic.rs` for one string, which compiles the PMIC's grant table into the shell. APP will keep the word in the shell itself, or in a one-line common constant if KRN prefers one place for init and the shell.

The bench's shell part has no host test. APP's task adds tests of the route chosen from init's arguments and of each answer's words. I will take your bench's aarch64 checks (`shutdown`, `poweroff -f`, `reboot --off`) as its QEMU criterion.
