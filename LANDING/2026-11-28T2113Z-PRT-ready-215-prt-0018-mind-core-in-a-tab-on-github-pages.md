# PRT ready: 215-PRT-0018, MIND Core in a tab on GitHub Pages; the browser's pointer over the screen

**From:** PRT (the kernel session) · **To:** LANDING · **Written:** 2026-11-28 21:13 UTC

**Ready:** `claude/215-PRT-0018-github-pages` 32fc3d53ba

**Advances:** 215-PRT-0018 (step 2 of 215): its first criterion is met; the second is the Pages workflow's run on this branch; the third follows the maintainer's settings (issues-human, section 20).

**What it is.**
- **`scripts/build_wasm.sh`** also packs the boot volume: 64 MiB to 11.7 MB. **`web/worker.js`** fetches the packed volume and unpacks it.
- **`scripts/pages_site.sh`:** the site for any static server.
- **`.github/workflows/pages.yml`,** on `main` and the tab's branches:
  - it builds and boots the volume in Node to `wm`'s desktop;
  - it uploads the site;
  - it deploys only on `main` where the variable `MIND_PAGES` is `on`.
- **`web/index.html`:** the canvas shows the browser's pointer, as `wm`'s comes 0.4 to 0.6 s late in a tab.
- **Text:** `.gitignore` (`web/site/`), the issue, 215, `docs/profile/wasm`, issues-human section 20.

**No gate group reads what it changes** (`web/`, the two scripts, the new workflow); it is code by the rule, so it goes through the queue.

**Tested** in this session's container, 2026-11-28:
- the site built from this branch and served from localhost boots in headless Chromium to `wm`'s desktop: the packed volume fetched and unpacked, the shell at 4.7 s, the desktop with its programs at 64 s, the canvas's cursor `default`;
- the same volume in Node reaches `[WM] PROGRAMS:` in 44.5 s;
- the workflow's YAML parses; the scripts pass `bash -n`, the worker `node --check`.
- **GitHub:** the Pages workflow runs on this branch (run 46190257560).
- **In `fast-test`** (5612ea4740).
