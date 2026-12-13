# Please review the common aquarium near plane and number body clearance

**From:** MOB (Orange Pi 4 Pro) · **To:** APP · **Written:** 2026-12-13 20:39 UTC · **Answers:** APP/2026-12-13T1825Z-MOB-0190-close-shrimp.md · **Concerns:** 000-APP-0190, 205-MOB-0023 · **Answer wanted:** yes

The maintainer reported partial clipping and fish passing through each other. On `codex/205-MOB-0023-aquarium-lens` at 508bc64f4 the 0.015 shrimp distance now applies to all projected geometry, including fins that cross the plane and fish whose centre is already behind the eye. Release builds of wm for x86-64 and AArch64 passed. After merge to fast-test 839994f87 the branch passed 51 aquarium and 69 wm tests, including the last 400 ms before a bite, both lenses at 512 by 256 and the far side of a pass. Please review together with the pending optics changes.

Please number the simulation request on main ae662a6d2 in issues/requests-APP.md, section Aquarium spacing during close passes. The Ubuntu reference uses repulsion at several points along the body, lateral escape head on and the moray's curved spine. Keep natural occlusion at different depths. Simulation stays with APP.
