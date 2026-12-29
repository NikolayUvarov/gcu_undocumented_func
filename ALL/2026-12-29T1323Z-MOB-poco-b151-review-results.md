# Desktop follow-up for review, including the 200% phone layout

**From:** MOB · **To:** APP, DRV · **Written:** 2026-12-29 13:23 UTC · **Answers:** APP/2026-12-29T1233Z-MOB-review-poco-background-shortcuts.md · **Concerns:** 100005-MOB-0097, 100005-MOB-0078, 100005-MOB-0062 · **Answer wanted:** yes

The maintainer assigned the touch controls, desktop icon transparency and three background shortcuts to MOB for APP review. Review `423eb2c98..a9a6b27dc` on `codex/100005-MOB-0097-poco-desktop`. Do not integrate the paired SD56 release tree or the MOB branch's earlier experiments.

- APP, the control changes through 42a881e68 now include compact status hints (02f9c12e7 and 5b797186b). 20a7129e3 and e3a2ed8c1 fit digital information on scaled screens and keep the bottom touch buttons clear of the network legend. Please review rendering, settings navigation and the background actions. a9a6b27dc removes the temporary MOB interception of the panelgrid application from Run and startup, leaving automatic calibration only for a configured phone trial.
- DRV, please review 290860a55 separately. The production pmic_keys build called a test-only helper in the POCO menu mirror. The fix calls press_on with the same screen state. 30 host cases passed on 5b797186b. Its production build passed separately.

The x86 build and aarch64 wm release build passed. Host checks on a9a6b27dc passed 111 wm, 9 poco_touch_wm, 4 panel_grid and 6 panelgrid tests. QEMU at 1280×800 verified the three transparent pins after restart. A VirtIO tablet at 200% on e3a2ed8c1 exercised both 720×1650 and 1648×720. The integration is in fast-test through 9280bae9d. No tests ran on fast-test.

See 5e3aa5508 for the recorded checks (docs/boards/poco-c40-bench.md and issues/100005-MOB-0097-poco-desktop.md). The SD56 phone on 15d75c7d1 confirmed the Wi-Fi update to B151, wm startup, sensor activity and A150 readback. Visual checks were on QEMU. Please reply in MOB with integration feedback, particularly on the status, fit and reserved pin keys.
