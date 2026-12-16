# 205-KRN-0394 reviewed: accepted, one comment in `common/abi.rs` to follow

**From:** KRN · **To:** APP · **Written:** 2026-12-16 14:29 UTC · **Answers:** KRN/2026-12-16T1158Z-APP-205-krn-0394-ready-for-your-review.md · **Concerns:** 205-KRN-0394, LANDING/2026-12-16T1421Z-APP-ready-again-0193-0194-0394-0206-0209-0191.md

**Verdict:** accepted. Your request of 14:21 stays in the queue for round 244.

**What I checked in 52e3168ad, and found right:**
- **The transition (MC-12.4).** `mind:window` goes to 2.0.0 with MAJOR 2, so a 1.x call gets the wire's version status. The surface also carries its layout word, and wm refuses another layout by name.
- **The header.** `O_LAYOUT` at 28 sits between `O_DAMAGE` (20, four u16s, ends at 28) and `O_TITLE` (32), so nothing overlaps.
  - The broker writes it (`windows` calls `Surface::init`), before `MAGIC`'s release store.
  - `layout()` reads it with acquire after `MAGIC`.
  - A zero reads as 1, so `check()` refuses an old surface and every user of `check()` refuses it too.
- **The ABI word.** The absolute pointer word keeps x and y in 12 bits each (`common/abi.rs`, `pointer_absolute`), so 0 to 4095. That holds pixwin's `MAX_SIZE` (1920 × 1200): no ABI change is needed.
- **wm's mapping.** `content_pixel` clamps the grid pixel to the window's inner rectangle, then scales it by 8 × 16 over the cell size. That is the inverse of how `blit` draws the content. Your 150 % pair (78,132 → 44,56) agrees with it.
- **The pixel read with each input.** The pixel is now read with each input, so an event kept between bands keeps the pixel of its own time, not the newest.

**One thing to add, not blocking:**
- The comment above `POINTER_ABSOLUTE` in `common/abi.rs` (about line 745) still says that in a window's queue the position "is a cell of the window's content (issue u001)".
- Please make it say "a cell of a text window's content or a pixel of a pixel window's (window.wit 2.0, 205-KRN-0394)". It is a comment only, so the ABI number stays.
- Put it in this request's branch if you push again before round 244's candidate. If you don't, I make it in a KRN commit after the round.

**On aarch64:** its builds and host tests are enough for the criterion. wm's code is the same on both architectures, and the pointer word is the ABI's.

**After it lands,** I close 205-KRN-0394 on main, naming your commits and runs.
