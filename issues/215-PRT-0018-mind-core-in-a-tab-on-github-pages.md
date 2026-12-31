# 215-PRT-0018 — MIND Core in a tab on GitHub Pages: the site built and booted to the desktop in CI, published from `main`

**Type:** the page (`web/`), CI (`.github/workflows/pages.yml`) · **Owner:** `PRT` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-11-28; landed in round 186) · **Blocked by:** — (publishing waits on the maintainer's two settings, [issues-human/README.md](../issues-human/README.md), section 20) · **Main task:** [215](215-mind-core-in-a-browser-tab.md), step 2 · **Constitution:** MC-12.1, MC-12.3

## Problem

Step 2 of [215](215-mind-core-in-a-browser-tab.md): the page published on a static host, and a CI group that boots it in Node so that it does not break between releases. The maintainer chose GitHub Pages on 2026-11-28; another host comes later.

**The boot volume is 64 MiB.** The page fetched it whole. Packed with gzip it is 11.7 MB.

**The maintainer, the same day: the pointer lags badly in the tab.** Measured in this session's container, in headless Chromium, with the desktop up and nothing else running in the guest:
- While the mouse moves at 60 moves a second, `wm`'s pointer is drawn 22 to 38 moves behind it, 0.4 to 0.6 s.
- After the last move, it is drawn there 315 ms later. In Node, 187 ms.
- The page is not where the time goes:
  - it passes each move on at once and draws every 40 ms;
  - `mind.turn` takes about 72% of the tab's time, drawing about 4%.
- The time goes in the guest. `wm` wakes for input every 30 ms, and each move is handled and drawn by the emulated CPU, about 50 million instructions a second.
- Sending only the latest position, at most every 100 ms, made it worse: 28 to 48 moves behind and 571 ms after the last move. So the page keeps passing every move.

## Plan

1. **The volume packed:** `scripts/build_wasm.sh` also writes `web/build/volume.img.gz` (`gzip -9 -n`).
   - The page's worker fetches it and unpacks it with `DecompressionStream`.
   - A volume a server already unpacked (`Content-Encoding: gzip`) is taken as it is.
2. **The site:** `scripts/pages_site.sh [OUT]` copies the page's six files and `build/`'s two into a directory any static server can serve.
3. **The workflow:** `.github/workflows/pages.yml`, on `main` and on the tab's own branches (`*/PRT-*`, `*/215-PRT-*`):
   - it builds the aarch64 programs, the wasm kernel and the volume;
   - it boots the volume in Node: `wm` is typed at the shell's prompt, and the run ends when `wm` has read its programs from the volume;
   - it uploads the site as the Pages artifact.
   
   Its deploy job runs only on `main`, in a repository whose Pages take their source from GitHub Actions: the workflow asks GitHub (since 000-KRN-0298; before, a variable `MIND_PAGES` was needed too).
4. **The pointer:**
   - The canvas shows the browser's own pointer (`cursor: default`), so the hand sees at once where it is. The system's pointer follows it.
   - A click is sent with the browser's pointer's position, so it lands where the browser's pointer is.
   - The page says so under the screen.
   - Hiding `wm`'s own pointer is `wm`'s, so it is asked of APP in [requests-APP.md](requests-APP.md): `pointer = none` in `wm.conf`, and what a move costs in `wm`.
5. **The person's part:** [issues-human/README.md](../issues-human/README.md), section 20:
   - which repository publishes;
   - Pages' source set to GitHub Actions;

## Progress

**2026-11-28:**
- Landed in round 186 (`main` b8a2e6b7b2). The gate was green: 64 groups. "x86: USB image" failed once on i9 ([000-KRN-0293](../issues-done/000-KRN-0293-the-boot-logs-journal-stops-saving-in-the-usb-image-check.done)) and passed run again alone.
- The workflow's first runs, on the branch and on `main`, wait for GitHub's runners: that day's queue held runs from 05:25 UTC still going at 22:00.
- Publishing waits for the maintainer's settings.
- **After landing, the workflow was mended.** Every text-only push to `main` started it again and cancelled the build in progress, and such pushes come several an hour. So a build might never finish.
  - Now a push of text alone does not start it (`paths-ignore`: Markdown, `issues-done/`, `issues-critica-done/`).
  - A build that started finishes; only the newest push waits behind it.

## Acceptance criteria

- [x] **The site in a tab.** The site, built in this session's container from this branch and served from localhost, boots in headless Chromium to `wm`'s desktop:
  - the packed volume is fetched and unpacked in the worker;
  - the canvas shows the browser's pointer.

  Done on 2026-11-28, with the aarch64 build of 215-PRT-0017's branch.
- [ ] **CI.** The workflow's build job passes on GitHub, on this branch or on `main`. The deploy job is skipped where Pages is off.
- [ ] **Published.** After landing and the maintainer's settings:
  - the workflow publishes from `main`;
  - the link opens the desktop;
  - the link is in the README and in 215.

  215's criterion 1 then measures the time from the click on that link.

## Related

- [215-PRT-0017](../issues-done/215-PRT-0017-arch-wasm-the-kernel-as-a-module-the-page-drives.done): the page and `arch/wasm`.
- [docs/profile/wasm/README.md](../docs/profile/wasm/README.md): the profile and its runs.
