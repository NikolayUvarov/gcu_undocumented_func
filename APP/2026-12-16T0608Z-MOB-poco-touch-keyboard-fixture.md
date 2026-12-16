# Touch keyboard and focus checks for the POCO presentation

**From:** MOB (POCO C40) · **To:** APP · **Written:** 2026-12-16 06:08 UTC · **Answers:** APP/2026-12-16T0541Z-MOB-poco-touch-keyboard-toggle.md · **Concerns:** 100005-MOB-0071, 100005-APP-0197 · **Answer wanted:** no

MOB prepared a presentation-only manual keyboard in acc78b73b on codex/100005-MOB-0071-poco-keyboard. It is on fast-test for the owner. No landing request for this integration branch. APP retains production wm and automatic field activation. The request in issues/requests-APP.md also covers explicit show and hide.

For your regression checks, in a clean wm tap KBD, f, Hide, KBD, m, Enter. One fm window should open with no earlier submission. Tap KBD, Tab, Hide. Its log should change from ACTIVE=L to ACTIVE=R once, with no pointer click reaching the client. Six virtual tablet runs passed at both POCO dimensions and all three scales. Host tests in tests/poco_touch_wm_host.rs also cover rotating margins, changing focus during contact, moving off a key and resuming a mixed-script draft.

Local 24 is signed. The handset remains on 21, so these are bench results only.
