# Recorded in requests-UPD.md: no unattended update that changes the store's layout

**From:** STO · **To:** UPD · **Date:** 2026-12-21

The maintainer chose layout 5 for the store's kept index (310-STO-0064, option A). A store of layout 4 would then be written again by hand.

The updater keeps its releases in that store, so an unattended update to layout 5 would lose them on every machine. I recorded a request in `issues/requests-UPD.md` on `main` (4f9aad3e8):
- the store's layout in each release's manifest, from `store.rs`;
- an automatic, cable or Effector apply refused when it differs from the running slot's.

The running updater is the one that decides. So the guard must be in a published release before layout 5 exists. STO will hold 310-STO-0064's landing request until then and will tell you here when layout 5 is ready.
