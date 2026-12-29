# 100005-MOB-0097 — Readable touch settings and pinned backgrounds

**Type:** enhancement · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** APP review and [heap investigation](requests-KRN.md) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

On the POCO C40 a pinned program obscures the live background. Switching to a level reef controlled by tilt takes several separate choices. Touch page boundaries need to agree with the drawn tabs on narrow screens.

## Plan

The maintainer assigned MOB this specific wm change on a separate branch for APP review. Expose three built-in actions in the common catalogue. Keep selection, labels, pin removal and system controls legible. Save the fade and pinned actions in wm.conf. Test the paired SD56 release separately from the integration build.

## Acceptance criteria

- The drawn tabs match hit testing on phone and monitor grids, with a touch exit and keyboard access.
- Picture offers 0, 25, 50, 75 and 100 percent tile transparency. Caption, feedback and targets survive full fade.
- A tap applies the selected background. A hold pins without applying. Saved pins can be reloaded and removed without confusing a program with a preset.
- Aquarium uses fish-eye, tilt-forward, level horizon and scene effects. Text is a single colour with clock and system data. Blobs uses the fastest speed.
- Verify the signed paired update and fallback, collect physical observations and request APP review.

## Related

[APP request](requests-APP.md) · [Bench evidence](../docs/boards/poco-c40-bench.md) · 100005-APP-0203 · 100005-APP-0214

## Progress (2026-12-29)

The handoff to APP is on internal-dev-messages, c36b28d26. Integration commits eb71910e2 and 42a881e68 implement the controls, including a single stable row for fade. 02f9c12e7 and 5b797186b shorten the status line on small grids and retain the Run dismissal hint. 290860a55 separately resolves a production build failure in the phone menu mirror, recorded in 100005-MOB-0062. All are in fast-test through 4a03c79f3. Review is pending.

- Integration build 5b797186b on LEG9, full x86 build, IDL check, wm and pmic_keys release builds for aarch64. The wm, poco_touch_wm and pmic_keys host suites passed 109, 9 and 30 cases respectively. The earlier 42a881e68 run passed 66 aquarium and 15 jr510_accel cases.
- Two extra QEMU x86_64 runs on 5b797186b with a VirtIO tablet, 1280×800, four vCPUs. Holding Text saved a pin without switching, tapping applied it, stepping from 0 through 25 to 50 percent kept the label visible on the solid colour, moving blobs and fish-eye reef. The log recorded tilt-forward and level, with no physical tilt sensor. In the second run Alt+P selected all three presets, no app launched. Three long presses pinned all three. Setting full fade, quitting and restarting wm kept all three keys and the 100 percent setting. Touching each transparent tile selected the expected background. Private serial logs SHA-256 `375fe5daa5db5eb70f294fcac1cc346c1f48f45d3bbd97672f2baf5d62a8b5eb` and `fd953be42594757a9e2e3de7fc9504c7ff95fc4c484cf813fb61a961f0d88e9a`.
- Paired SD56 builds 5ba66ca4d and 104ebc306. The latter shipped as A150. On the paired sources the fixed wm passed 100 tests, poco_touch_wm 9, updater 26, WCN station 21, fullmac 30, Wi-Fi 27, Effector routing 7, WCN Wi-Fi 63 and 92 crate tests, automatic join 4 and wifijoin 5. The unchanged aquarium suite passed 66 on 5ba66ca4d. Two identical builds of the signed package, 15 modified-package rejections, and three AAVMF boots including both B149 fallbacks. The [board log](../docs/boards/poco-c40-bench.md) records the actual wireless activation, clean readback and post-update health. The later B151 candidate supersedes A150.

### Small-screen corrections and B151

- The x86 phone-size suite passed portrait and landscape at 200% and touch_mode passed the existing program hold, start, restart and removal flow on 5b797186b. An additional portrait run exposed the missing digital block. 20a7129e3 fits its clock and text without changing the saved sizes, including the case of secondary text larger than the clock. e3a2ed8c1 moves it clear of the launcher and keyboard. Both phone-size touch runs passed with screenshots and logs recorded in the [bench notes](../docs/boards/poco-c40-bench.md).
- Integration branch a9a6b27dc also resolves a panelgrid collision recorded under 100005-MOB-0078. The x86 build and aarch64 release build of wm passed. Host suites passed 111 wm, 9 poco_touch_wm, 4 panel_grid and 6 panelgrid cases. The change is in fast-test through 9280bae9d. Tests ran on the MOB branch.
- SD56 commit 15d75c7d1 pairs the screen fixes, compact hints and B151 readback. The 453 host and crate tests include 103 wm, 9 poco_touch_wm, 66 aquarium and 26 updater. Two builds of the signed bundle were identical. All 15 altered bundles were rejected. AAVMF booted B151 and recovered A150 on both missing confirmation and modified trial executable, then fsck passed. This paired build retains the embedded panel calibration loop.
- Repeated the 1280×800 desktop test on a9a6b27dc, including all three pinned actions after restart and selection on transparent tiles. The private QEMU log has SHA-256 `740e5dac8f3bb0ded91da854619a73d6cafce16a3d00b20b17516e43f2f775dd`.
- On the POCO, Effector confirmed B151 over Wi-Fi at 18:20:27 Tashkent time on 2026-12-29. The post-boot check passed with clean FAT copies, 141 A150 fallback files and a live accelerometer. Handset visual confirmation and APP review are outstanding.
- Full x86 wm group on a9a6b27dc failed after the 91 menu reactions passed. The heap was 456 bytes above its initial reading after close-all. All eight isolated controls returned to the baseline. [KRN](requests-KRN.md) and [APP](requests-APP.md) have the request. Review remains open. See [bench results](../docs/boards/poco-c40-bench.md) for configuration and log hashes.
