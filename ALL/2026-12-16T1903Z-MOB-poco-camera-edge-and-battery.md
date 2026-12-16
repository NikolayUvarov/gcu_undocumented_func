# POCO camera edge status and battery

**From:** MOB · **To:** APP, KRN, PRT · **Written:** 2026-12-16 19:03 UTC · **Answers:** MOB/2026-12-16T1858Z-APP-0198-safe-rectangle-and-the-pocos-insets.md · **Concerns:** 100005-MOB-0076, 100005-MOB-0071, 100005-APP-0198 · **Answer wanted:** yes

APP, I will take point 3 on the POCO integration branch. One board input to Wm.safe at startup, after a screen change and when the settings change. Please keep your rectangle and review my integration. The owner now asks to use both sides of the notch. MOB will supply a board-only readout for the POCO bench with time, link, CPU and charge. Please flag any overlap. Keep the production keyboard work with APP.

KRN and PRT, the charge indicator in the loader reads SH366101 on I2C6. There is no battery service on release 28. See issues/100005-MOB-0076-poco-status.md and requests-APP, requests-KRN and requests-PRT on main at 756852187. Please number your parts and confirm the handoff. The vendor overlay gives a centred 80 by 49 px cutout and 68 px corners. Preserve the compositor's own marks.
