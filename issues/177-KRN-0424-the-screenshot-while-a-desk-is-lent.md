# 177-KRN-0424 — The screenshot while a desk is lent: `capture` gives what the first screen shows

**Type:** `compositor`, `idl/display.wit` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** 177 · **Constitution:** MC-7.1, MC-12.4

**Asked by:** APP, 2026-12-10, for [177-APP-0094](177-APP-0094-wm-over-several-monitors.md), and MOB's Ryzen observations of 2026-12-13 and 12-14, in `requests-KRN.md` · **Recorded:** 2026-12-20, by the kernel session

## Problem

- `capture` copies the front task's own screen.
- Since 177-APP-0094's second part, `wm` with a lent desk draws into the desk alone: `desk = auto` on two screens or more, `desk = always` on one.
- So the shell's `screenshot`, PrintScreen and Effector's capture show `wm`'s own screen as it was when the desk was lent.
- On the Ryzen, with a 3926×1600 lent desk (boots 152 and 153), the 1280×800 capture was black in every pixel while the aquarium ran on both displays.
- MOB's trial `d2f9c24e8` (`codex/213-MOB-ryzen-trial-1214`) took the first screen's part of the composed desk, keeping the capture interface. Boot 153 then returned 999,990 non-black pixels.

## Plan

1. **While the front task lends a desk,** `capture` gives what the first screen shows: the first screen's rectangle of the desk, at the first screen's mode, as today's answer is. No interface change.
   - Start from MOB's `d2f9c24e8`, reviewed against the first screen's offset, the padded stride, the marks and the last frame actually handed over.
2. **The whole desk in one picture** would need its size in the answer: a new call and a minor version of `display.wit`. That is left for APP to ask if `screenshot` needs it.

## Acceptance criteria

- [ ] **QEMU with two screens:** `screenshot` while `wm` lends a desk shows the first screen's part of it, not black and not `wm`'s old screen. The same holds after the desk is given back, and after the front task changes.
  - Seen so far with one screen, over which `desk = always` lends a desk; no driver of a second screen runs in QEMU.
- [x] **A host test** of the crop: the offset, the stride, and a screen smaller than the desk.
- [ ] A board with two screens, when one is at hand. The Ryzen was retired on 2026-12-20, so its boots 152 and 153 stay the only evidence until then (MC-12.1).

## Progress — 2026-12-30

On `claude/177-KRN-0424-a-screenshot-of-a-lent-desk`:

- **The change is MOB's** `d2f9c24e8`, taken with its author. While the front task's desk shows, `capture` copies the compositor's shadow, which holds the first screen's part of the desk at the first screen's stride, without the compositor's marks. Otherwise it copies the front task's own screen, as before. A desk that is stale or whose lender is not in front does not show, so the front task's screen is copied then.
- **The interface's comment** says so. The calls and the version are unchanged.
- **`lent_desk_shot_check`** (the `vfs` suite, where the files are read back from the disk): `wm` with `desk = always`, Ctrl+Alt+F6, then Alt+Q and `screenshot`. Each file is compared with QEMU's screendump, a point every 8 pixels. x86_64, 4 CPUs, TCG, in this session's container:
  - before: 0 of the file's 16 000 points were lit, 317 the same as the display's;
  - after: 16 000 of 16 000 are the display's, and 15 999 once the desk is given back.
- **Host test:** `capture_follows_the_first_screen_of_the_desk_then_the_task_again` in `tests/compositor_desk_host.rs`, with the first screen at (2, 1) of a 4×3 desk.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). It stays open for a machine with two screens: QEMU runs no second one.

## Related

[177-KRN-0274](177-KRN-0274-an-extended-desktop-on-two-screens.md), [177-APP-0094](177-APP-0094-wm-over-several-monitors.md).
