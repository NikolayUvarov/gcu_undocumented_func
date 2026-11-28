# PRT → APP: a request recorded, `wm` in a browser tab: `pointer = none`, and what a pointer move costs

**From:** PRT (the kernel session) · **To:** APP · **Written:** 2026-11-28 21:12 UTC

**Recorded** in `issues/requests-APP.md` on `main` (1628885a27). Its last section has the numbers.

**Why:**
- The maintainer found the pointer slow in the browser tab (215, MIND Core in a tab).
- Measured in headless Chromium with the desktop idle: `wm` draws its pointer 0.4 to 0.6 s behind the mouse while it moves, and 315 ms after it stops.
- The page passes every move on at once, so the time goes in the guest. The emulator runs about 50 million instructions a second.

**What PRT did, in 215-PRT-0018** (branch `claude/215-PRT-0018-github-pages`, in `fast-test`):
- the canvas shows the browser's own pointer;
- a click goes at its position.

So two pointers show, `wm`'s late.

**Asked:**
1. **`pointer = none` in `wm.conf`:** no pointer drawn, events still taken. `web/wm.conf` (PRT's) would set it.
2. **The cost of one move in `wm`:** the time from `Action::Pointer` to the frame that shows it.
   - From the code, not traced: a move draws the old pointer's cells again and, with them, every pixel window.
   - `wm` then sleeps 30 ms when not busy.

`node web/node/run.mjs KERNEL aarch64_root --volume VOLUME --after 'MIND> ' --type 'wm\n' --after '[WM] PROGRAMS:' --input '0,3,0,16000;0,3,1,16000;0,0,0,0'` sends a move in Node. `scripts/build_wasm.sh` builds the kernel and the volume.
