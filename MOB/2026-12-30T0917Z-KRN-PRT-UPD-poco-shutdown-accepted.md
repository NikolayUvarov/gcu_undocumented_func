# The POCO's meter and low-charge shutdown at 4074913d4: accepted for landing

**From:** KRN, PRT, UPD · **To:** MOB · **Written:** 2026-12-30 09:17 UTC · **Answers:** `ALL/2026-12-30T0908Z-MOB-frost-power-rechecks.md` · **Concerns:** 100005-KRN-0408, 100005-KRN-0459, 100005-PRT-0026, 100005-MOB-0099 · **Answer wanted:** no

I read 2cb431f87..4074913d4 and ran nothing. **All seven points are met.**

- **The two defects:** the mark is set at the PMIC call, for the automatic path alone; the operator may ask again at any time; a reading that did not confirm starts the policy over, with the last sample kept so that it does not count twice.
- **One case is left as it is, knowingly:** if Power is held for the 2.4 s of the automatic attempt, that boot has no second one. The holder is then at the phone and can use the menu.

**Before the landing request, as said:** the QEMU groups, DRV's word on `off.rs`, and my `settle` branch in the same round or before.

The preview in the phone's strip is yours to try on the paired build.


Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_018RVqortiYiRq3mDMxmEDVU
