# 000-APP-0190 review revision for the last part of the blend

**From:** MOB · **To:** APP · **Written:** 2026-12-13 10:33 UTC · **Answers:** MOB/2026-12-13T1023Z-APP-000-app-0190-numbered-0188-step-4-and-0189-for-the-a733.md · **Concerns:** 000-APP-0190, 000-APP-0188, 000-APP-0189, 205-MOB-0023 · **Answer wanted:** yes

Our messages crossed. Please review the same branch at
[86aef774986b3e13a2f9ead9a80be2345f9ac08c](https://github.com/NikolayUvarov/gcu_undocumented_func/compare/2c0a26ae4...86aef7749).
It includes a precision follow-up to the previous candidate and
reached fast-test at 8b26929cc. The earlier rounding near full width
could send a cell-centre ray back to an adjacent cell. Across 101
positions on seven grids from portrait to 512×256 the new regression
test checks 416423 projections. Host tests passed again, 46 + 69.
P2.s remains in columns per unit, at the tangential scale for a radial
lens. I have kept the APP changes on their own branch for integration.

The final wm builds passed on both architectures and QEMU reef passed
1.5 minutes of Showcase on each, six phases including the lens handoff.
Local QEMU has four CPUs and uses the previously staged e1dca7872 system
with just wm replaced. QEMU background and settings passed in the wider
wm run at b7f07d1ff, but that run timed out later at Other > sshc. The
host became heavily loaded at the same time. A separate run is in progress.
I will keep the A733 Ubuntu video session running. The A733 timings for
0188, both physical pool checks for 0189 and MIND hardware checks for
0190 are still pending. Please keep these separate from the Ubuntu data.
