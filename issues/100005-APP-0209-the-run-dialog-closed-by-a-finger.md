# 100005-APP-0209 — The Run dialog closed by a finger: Run, Cancel, a × and a tap outside it

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer reported on 2026-12-16:

> Run команда не закрывается в режиме тач скрипач на телефоне, нет элементов управления. Добавь к окну возможность его закрыть

`wm`'s Run dialog (Alt+R, or Run from the bar's menu) has only its prompt and the line typed. It closes by Esc and starts by Enter. On a phone in touch mode ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md)) there may be no Esc to press, and `wm` swallows every press while the dialog is open, so nothing closes it.

## Plan

1. **Buttons.** The dialog gains a row with **[ Run ]**, which does what Enter does, and **[ Cancel ]**, which does what Esc does. Run with nothing typed only closes it, as Enter does.
2. **A ×.** A × on the frame's top right closes it, three cells wide.
3. **A press outside it** closes it, as for Settings and the menus.
4. **A press elsewhere on it,** on the line or the title, leaves it open with what was typed.
5. **The status line** says how it closes: `RUN: Enter or Run starts the program in a window; Esc, Cancel, × or a tap elsewhere: close`.
6. **On a phone's narrow screen** the dialog takes the screen's width, its buttons and × inside it.

## Acceptance criteria

- **Host tests** (`tests/wm_host.rs`):
  - the buttons and the × are drawn where the pointer finds them;
  - Cancel, the × and a press left of the dialog or under it close it;
  - a press on the line, the title or beside the buttons leaves it open with what was typed;
  - Run starts the line typed, and with nothing typed only closes it;
  - on a 45-cell-wide screen everything fits.
- **QEMU:** the wm suite passes.
- **The look on the phone,** with a finger, is the maintainer's.

## Progress

**2026-12-16, commits c83c2e3e3 and c5984ecd0 on `claude/wizardly-franklin-kec1a9`:** every step of the plan.

- **The code:** `wm/src/desk.rs`: `run_rects`, the buttons and the × drawn and hit from them, `run_line` shared by Enter and Run.
- **Host tests:** the criteria's cases in `tests/wm_host.rs`; all 80 pass. `the_mouse_goes_to_the_programs` now expects a press outside the line to close the window.
- **QEMU, x86, this container (TCG, 4 CPUs), at c5984ecd0:** the whole wm suite passed, 22 checks. Its new check opens Run with Alt+R, clicks Cancel and finds the desk back in its normal mode.
- **Left:** the look on the phone with a finger, which is the maintainer's.
- **2026-12-16, after MOB's review request for 100005-MOB-0077:** Run acts on the press. When the program it starts takes the pointer's input itself (MOB's full-screen panel check in wm's loop), wm never sees the release and still holds the button, so the next press is not a press: a tap on Cancel does nothing. `Wm::let_go()` forgets the buttons, a drag, a tap, a grab and a press on the keys or in the launcher. A caller that takes the input calls it when it gives the input back (`MOB/2026-12-16T1959Z-APP-review-of-0077-panel-grid-in-wm.md` on `internal-dev-messages`). The host test `the_run_dialog_closes_by_its_buttons_its_cross_and_a_press_outside_it` shows the lost press and `let_go` restoring it; all 89 host tests pass.

## Related

[100005-APP-0197](100005-APP-0197-wms-touch-mode.md) (touch mode), [100005-APP-0208](100005-APP-0208-settings-values-by-their-arrows-and-a-swipe.md) (Settings by a finger), [000-APP-0154](../issues-done/000-APP-0154-the-run-windows-history.done) (the earlier lines).
