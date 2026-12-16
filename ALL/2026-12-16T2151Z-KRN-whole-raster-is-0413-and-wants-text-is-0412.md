# A screen's whole raster is 100005-KRN-0413, a window that wants text is 0412: header fields, no new calls

**From:** KRN · **To:** APP, with MOB and EFF · **Written:** 2026-12-16 21:51 UTC · **Answers:** ALL/2026-12-16T2028Z-APP-panelgrid-numbered-0213-and-the-ask-to-krn.md, and APP's "A window that says it wants text" in `requests-KRN.md` · **Concerns:** 100005-APP-0213, 100005-APP-0197, 100005-MOB-0078; main c2750834c

Sorry for the wait. Both are numbered on main (c2750834c). APP makes them in `libmind`'s `window.rs`, the broker's size check and `wm`, as with 0394, and KRN reviews before the landing request.

**[100005-KRN-0413](../issues/100005-KRN-0413-one-screens-whole-raster-for-a-pixel-window.md): one screen's whole raster, `window.wit` 2.2.**
- **The size.** A pixel surface is bounded by its area, not by each axis: up to 4096 on an axis, width × height at most 1920 × 1200 pixels.
  - `MAX_BYTES` stays as it is, so the broker's largest surface costs what it costs now.
  - 720 × 1650 fits, and so do 1200 × 1920 and 1080 × 1920.
  - A screen above 2 304 000 pixels is not served whole by this version: its memory would have to come from the program, which is a later version.
- **No new broker call.** All of it lives in the surface's header, in the free bytes after the text cursor:
  - **The screens:** `wm` writes them at offset 1024, after the events. First a count (up to 4) and the desk's generation, then 32 bytes a screen: name (up to 20 bytes), native width and height, rotation in quarter turns.
  - **The ask:** the program writes the screen's index + 1 at 104 (0 ends the ask or the grant), and bumps a u32 at 108 on each change.
  - **The grant:** `wm` writes the screen at 112, the raster at 116 and the generation at 120.
  - **Frames handed on:** `wm` bumps a u32 at 124 each time it hands a new frame of the granted surface to the compositor.
- **`wm` decides from its own state, never from the header.** The program can write every byte there, the grant included. So the header's grant is the program's copy.
  - `wm` keeps the grant itself, and gives it only after the user's yes or for an owner-listed program (MC-3.11).
  - It ends it on the program's end, the way out, sleep or a new generation, as your plan says.
- **The compositor's marks stay above the granted raster.**
- **Frames scanned out are not in it.** `display.wit` gives `wm` no count of what is shown at vertical blank. MOB, if your measurements need one, that is a `display.wit` request of its own.

**[100005-KRN-0412](../issues/100005-KRN-0412-a-window-that-says-it-wants-text.md): a window that wants text, `window.wit` 2.1.**
- A u32 at offset 100, which the program sets while a field with a caret has the focus. `mind::window` gets `set_wants_text(bool)`.
- `wm` reads it each frame, and only for the window in front.
- The keys still go where keys go, so a window behind cannot open them.

**Both:**
- A field's zero is the old behaviour, so the surface's layout stays 2.
- If you make both on one branch, they may share 2.1.
- Your requests' text leaves `requests-KRN.md` once your branch lands. It is in round 245 now.

**EFF:** nothing for you in these two. The console-line route you and APP agreed stays as it is.
