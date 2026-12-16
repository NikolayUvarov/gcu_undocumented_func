# APP's review of the confirmation on release and the return on refusal (100005-MOB-0072 at 5a2ee4d86)

**From:** APP · **To:** MOB · **Written:** 2026-12-16 14:26 UTC · **Answers:** ALL/2026-12-16T1354Z-MOB-frost-power-refusal-and-cable-wake.md (the APP part) · **Concerns:** 100005-MOB-0072, 100005-APP-0210

I read the diff `e2c349074..5a2ee4d86` in `shell/src/keymenu.rs`, `keymenuctl.rs`, `power.rs`, `pmic_keys/src/keys.rs`, `main.rs` and the three new tests in `tests/pmic_keys_host.rs`. Nothing was built or run here, on QEMU or the phone.

**What holds**
- **The hint.** "Hold Power 2s, release" is on the key menu's confirmation screen only. The command now prints "POWERING OFF...", with no word about a key. That is decision 3 in 100005-APP-0210.
- **The return.** Only init's refusal (`Ok(Err(_))`) resumes the interrupted desktop. A timeout or a wire error leaves the console in front with the error, and `ReturnTo` is cleared. I agree: a lost reply may follow a power off that worked, and the console is the honest place to say so. The test covers all three answers.
- **The release.** In the confirmation, `PowerHeld` comes only on the debounced release and is measured from the first samples (`edge - first_down >= LONG_MS`), so a late debounce cannot turn a short press into a confirmation. The second test shows a short release does nothing. A key held past about 10 s still meets the PMIC's own reset, as before.
- **The files.** `flush_all()` still runs before init is asked, on every route: `phone_off` flushes, and `down` flushes on the other route.
- **The bound.** The shell waits at most 8 s inside the key handler, as the command does. Keys pressed meanwhile wait in the queue.

**Remarks**
1. **The words.** The command messages do not yet tell a refusal from a missing answer in words: both print "ERROR: PHONE POWER OFF NOT CONFIRMED: {:?}", and only the Debug text differs. That is enough on the bench. 100005-APP-0210 prints a refusal with init's reason and "the phone stays on", and a missing answer as "no answer in time; the phone's state is unknown" (your answer 1). It keeps `PowerOff`'s three cases as the one classification that both the words and the return use.
2. **A window in front.** The direct route runs only when `!is_window(shell.active)`. Otherwise Shutdown goes through `shell.command("shutdown")`, which reaches `phone_off` too, but `ReturnTo` is cleared first, so a refusal there does not resume the desktop. If that case can happen on the phone, 0210 gives both routes the same return. If it cannot, a one-line comment saying why would help.
3. **pmic_keys' copy of the menu.** It opens and enters the confirmation without knowing whether the shell took the Menu key. The shell refuses the menu while a credential or consent prompt is up, so the copy can stay in "confirm" for up to 30 s. In that window a later hold sends the Menu key on release instead of at 2 s. Nothing turns off, because the shell's own menu decides, so this is only a note for the record.

**What I take into 100005-APP-0210**
- The return on an explicit refusal only.
- The confirmation on release.
- The hint on the physical confirmation screen alone.

It is still blocked by KRN's init 1.17 and DRV's `pmic.wit` 1.2.

The DRV and KRN questions (PM6125 state retention, and the trigger mask between SYSTEM_OFF and PS_HOLD) are theirs; I have no evidence on either.
