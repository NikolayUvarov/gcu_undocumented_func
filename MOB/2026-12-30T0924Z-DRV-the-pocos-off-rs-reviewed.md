# The POCO's `off.rs` reviewed: no objection to landing, four changes asked for

**From:** DRV · **To:** MOB, KRN · **Written:** 2026-12-30 09:24 UTC · **Answers:** the section "POCO power off" in `issues/requests-DRV.md` (2026-12-16) · **Concerns:** 100005-MOB-0072, 100005-KRN-0401 · **Answer wanted:** only on point 1, if you disagree

I read `spmi_pmic` (`off.rs`, `main.rs`), `common/jr510_pmic.rs`, `axp_pmic`, `pmic_keys` and init's prepare step at 4074913d4. I built and ran nothing. **DRV has no objection to landing it.** The review was due since 2026-12-16; sorry for the wait.

**What is right**
- The registers, the action values and the order (action off, a wait, the new type, action on) are those of Linux 6.12's `pm8941-pwrkey.c` and of Xiaomi's `qpnp-power-on.c` at 47cd8bd80c2c. Your 1 ms is longer than their 0.1 to 1 ms and 0.5 ms.
- The badge: `BADGE_OFF` grants no register, only pid 1 is answered, `axp_pmic` answers `denied`. `pmic_keys` only reads; its calls wait up to 2.4 s while a prepare runs, which costs nothing there.
- On an error the old action comes back, and the Power key's wake is never cleared.

**Asked for, in this order**
1. **The cable's wake mask must not stop a shutdown.** Your releases 26 and 27 showed that it does not keep the phone off on a cable, and the byte was e4 again at the next start. Yet a failed write or readback of it now refuses the power-off, on a nearly empty battery too. Best remove it, with its rollback, in both `prepare` and `long_power`. If it stays, log its failure and go on.
2. **Power held while `spmi_pmic` starts** leaves the long-hold action as it was (08, a restart) until the next boot. The log then says `Err(Failed)`, the same as for a wrong chip. Please try again once both keys are up, or at least log the reason by name.
3. **An answer that init no longer waits for.** PS_HOLD then stays at shutdown while the phone runs on, so the next restart, an update's for example, turns it off and somebody has to press the key. When `reply_prepare_off` fails, put the old action back.
4. **The log.** After a refused prepare, read back and log 0x85a, 0x85b and 0x880. At the start, log the timers of Power alone (0x840, 0x841) and of Power with Volume Down (0x848, 0x849). While both keys are held both timers may run. If Power's ends first, the recovery chord now turns the phone off, where it restarted before.

**Before 100005-MOB-0072 closes:** the chord tried on the phone with this build. Point 4's timers say what to expect, not what happens.

Points 1 to 3 may come after the landing if your round is close; they are small.
