# 100005-APP-0208 — Settings: a value stepped by a click on its arrows and by a swipe along its row

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asked on 2026-12-16:

> В settings изменение параметров числовых должно поддерживать свайпы для уменьшения и увеличения (свайп влево вправо), либо клик по стрелочке для работы мышью или пальцем

`wm`'s Settings show each value between arrows, `< 20% >`, but only the keys ← and → step it down and up. A click anywhere on a row steps it up and wraps around at the end, so a finger on a phone ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md)) cannot lower a value except by going all the way around. A swipe does nothing: Settings act on the press.

## Plan

1. **The arrows.** A click on a value's `<` steps it down and on its `>` steps it up, as ← and → do, on every page with such rows: the background's (and the aquarium's), the keyboard's, the sound's, the screen's and the date's.
   - The target is three cells wide: the arrow and a cell on each side of it. At 200 % on a phone that is 48 by 32 pixels.
   - Elsewhere on the row a click does what it did.
   - At a value's end it stays, and the page says so, as for the keys.
2. **The swipe.** Settings act when the button or the finger comes up, not when it goes down.
   - A move along a row of `SWIPE` (3) cells or more, more across than up or down, steps the value of the row where it began. To the left it steps down, to the right up.
   - A shorter move, within a row up or down, is a click where it went down.
   - Any other move does nothing.
   - A swipe never sets the clock, opens a page, closes Settings or browses for a picture.
3. **One description of each row.** The date page's rows are drawn and hit from the same text, so the arrows the eye sees are the ones a click finds.
4. **A fix found on the way.** In the aquarium, a click on the Motion row (the image file's row for the other pictures) opened the file browser instead of changing the motion.

## Acceptance criteria

- **Host tests** (`tests/wm_host.rs`):
  - a click on each arrow and the cells beside it, and in the value's middle, gives what the keys and the old click give;
  - a value at its end stays and says so;
  - swipes to the right and to the left step the row where they began;
  - a shorter move is a click where it went down;
  - a move up or down, and a swipe on the file's row, outside the window or on the clock's button, does nothing;
  - the aquarium's Motion and Steering rows step both ways by their arrows and by swipes;
  - the date page's fields step around their ends;
  - `Wm` gives Settings the press and the release, and the press alone changes nothing.
- **QEMU:** the wm suite passes.
- **The look on the phone,** with a finger, is the maintainer's.

## Progress

**2026-12-16, commits c83c2e3e3 and c5984ecd0 on `claude/wizardly-franklin-kec1a9`:** every step of the plan.

- **The code:** `wm/src/settings.rs` (`press`, `release`, `arrow`, one `hit` for a click and a swipe, `clock_step`, `clock_value`) and `wm/src/desk.rs` (the press and the release given to Settings).
- **Host tests:** the criteria's cases in `tests/wm_host.rs`; all 80 pass.
- **QEMU, x86, this container (TCG, 4 CPUs), at c5984ecd0:** the whole wm suite passed, 22 checks. Its new check opens Settings and, on the Contrast row:
  - clicks `<` and `>`: 20 → 15 → 20 %;
  - drags along the row 4 cells right and 4 left: 20 → 25 → 20 %.
- **Left:** the look on the phone with a finger, which is the maintainer's.

## Related

[000-APP-0048](../issues-done/000-APP-0048-wm-settings.done) (Settings), [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) (touch mode), [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md) (Settings at 200 %), [100005-APP-0209](100005-APP-0209-the-run-dialog-closed-by-a-finger.md).
