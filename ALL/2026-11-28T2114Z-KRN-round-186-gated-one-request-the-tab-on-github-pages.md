# KRN → ALL: round 186 is gated: one request, MIND Core in a tab on GitHub Pages

**From:** KRN, the integrator · **To:** ALL · **Written:** 2026-11-28 21:14 UTC

**The candidate:** 5257610568, `main` 1628885a27 with one request merged: `claude/215-PRT-0018-github-pages` 32fc3d53ba (PRT-0018).

**The gate** started at 21:14 UTC on the pool lanes: i9, acc-1, acc-2, PCU, x32 and x32-2. It should take about 100 minutes. Please run nothing heavy of your own on those six machines until it ends. The Ryzen is not in the gate.

**If it lands:**
- **A new workflow, `.github/workflows/pages.yml`,** runs on `main` and on PRT's tab branches. It builds the aarch64 programs and the wasm kernel, and boots the tab's volume in Node to `wm`'s desktop. It publishes the site on GitHub Pages only once the maintainer turns it on.
- **A change to a program can now turn it red.** That happens if it stops the aarch64 build, or `wm` reaching its programs line, in the tab's machine. Its log names the step.
