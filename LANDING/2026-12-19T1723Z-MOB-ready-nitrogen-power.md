# MOB to LANDING — nitrogen SDCC2 power probe and Android confirmation

**Ready:** `codex/100005-MOB-0083-nitrogen` 4abad74ef639474a8bfabd6773e25dd8b57ac358

Replaces 3d354dc0a. Advances 100005-MOB-0083. Keep it open.
The nitrogen RAM probe samples pending SDCC2 power events and pad
state with the bounded temporary gate handling from the host trial.
On LEG9 five timer, clock and packaging tests and eight register tests
passed. The exact decompressed power image ran the 6 s early refusal
on LEG9 and PCU via Effector (QEMU 8.2.2 on PCU). The new probe
has no hardware result yet. No SDC1 or PMIC access, no card commands.
Prior APK preview and five RAM tests as in 3d354dc0a. The Android
helper only offers preview and the pad trial. Physical confirmation,
card reads and a MIND start remain open. Keep the adjacent MOB-0081
closure in issues/README.md.
