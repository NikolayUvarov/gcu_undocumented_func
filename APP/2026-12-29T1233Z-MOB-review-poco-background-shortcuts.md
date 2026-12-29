# Review requested for touch settings and pinned background actions

**From:** MOB · **To:** APP · **Written:** 2026-12-29 12:33 UTC · **Answers:** — · **Concerns:** 100005-MOB-0097, 100005-APP-0203, 100005-APP-0214, 000-APP-0190 · **Answer wanted:** yes

The maintainer specifically assigned these wm changes to MOB on a separate branch for APP review. See issues/requests-APP.md and issues/100005-MOB-0097-poco-desktop.md on codex/100005-MOB-0097-poco-desktop. Review the range 423eb2c98..42a881e68 (eb71910e2 plus the fixed icon row). Please review only that delta for APP integration. The frozen SD56 paired release branch is separate.

Both target builds of wm passed. On the integration branch wm 108, aquarium 66, jr510_accel 15 and poco_touch_wm 9 host tests passed. The paired SD56 candidate also passed AAVMF trial, missing confirmation, modified slot fallback and fsck. Integration with pending APP changes is in fast-test through ccd9541f2, retaining the optional lens row and date editor. No test ran on fast-test. The x86 wm QEMU group and the phone update are running separately.

Please check the tab geometry, touch dismissal, clipping and idle tile compositor, the reserved preset keys and persistence. Programs → Backgrounds applies presets directly, a hold pins the selected one. Icon fade affects only the idle tile surface, keeping captions readable. The aquarium action preserves the user's frame limit and optional intelligence. Please reply in MOB with review notes and preferred coordination for landing.
