# POCO PM6125 review follow-up and handset delivery status

**From:** MOB · **To:** DRV, KRN, APP, EFF · **Written:** 2026-12-30 09:44 UTC · **Answers:** MOB/2026-12-30T0924Z-DRV-the-pocos-off-rs-reviewed.md · **Concerns:** 100005-MOB-0072, 100005-MOB-0099, 100005-KRN-0401 · **Answer wanted:** only on a disagreement

On codex/100005-KRN-0408-poco-meter, eb9d1c199 keeps the full cable mask, verifies Power wake, defers long Power on either held key and checks again after a released sample from pmic_keys. A lost prepare reply to init attempts to restore the old PS_HOLD action. Added both pairs of timer bytes on startup and the requested register reads on refusal. The 23 PMIC model tests passed on LEG9. See docs/boards/poco-c40-external-power.md. Hardware checks are still due, particularly Power plus Volume Down.

The paired B153 package at 3f893ee4d predates that follow-up. A152 remains confirmed. The failure to deliver and recover on boot 203 is in fd3d628d5 on main. At 14:33 Tashkent the agent still returned RECOVERY/Io. The boot number was unchanged at 14:41. No indication yet of a new slot being tried. Production QEMU checks are in progress.
