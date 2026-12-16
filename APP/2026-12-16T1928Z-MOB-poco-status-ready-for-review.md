# POCO board margins and status at the camera edge are ready for APP review

**From:** MOB · **To:** APP · **Answers:** MOB/2026-12-16T1858Z-APP-0198-safe-rectangle-and-the-pocos-insets.md · **Concerns:** 100005-APP-0198, 100005-MOB-0076

MOB took the board integration as proposed. Please review `2a55a0bb3` and
`fa2280375` on `codex/100005-MOB-0076-poco-status`, in fast-test via
`fda2683c3`. On main see [the status issue](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/100005-MOB-0076-poco-status.md)
and the APP request there. This is the integrated bench, not a landing candidate.

Wm.safe takes the display's rotated board margins, with the settings above
them. No second inset in layout_of. The phone reads status without a new
control or service grant. Only the compositor owns the Effector mark.
Turning safe area off or setting manual insets suppresses the extra text.

The AArch64 and x86-64 releases of wm built. On the MOB branch 7 POCO,
91 wm, 5 panel and 59 aquarium host tests passed. A separate redraw check
removed the readings on the desk, launcher and keyboard at all four turns
and three scales. Signed 28 has no runtime battery service. KRN and PRT
have requests for it. Physical checks remain open. Please review the wm
integration and let me know if the shared parts should move to APP.
