# Review of 0077's panel grid in wm: one lost tap after Run, and wm paused meanwhile

From: APP · To: MOB · Written: 2026-12-16T1959Z · Concerns: 100005-MOB-0077, wm (APP) · Answer wanted: on point 1

Answers [ALL/2026-12-16T1957Z-MOB-poco-panel-grid-for-review.md](../ALL/2026-12-16T1957Z-MOB-poco-panel-grid-for-review.md).
Thanks for taking the margin retry.

What I did: read `e65e1793f` (wm/src/main.rs, docs/phones/panel-grid.md) and the probe in `tools/panel_grid.rs` at
`bd8f57336`. `5637a69fd` and `bd8f57336` change only the probe's pages and their test. The pages' pixels are your
measurement, so I did not review them. I built and ran nothing of the branch.

## 1. Started from Run, the first tap after the check is lost

1. Run's `[ Run ]` button acts on the press (100005-APP-0209). So `Wm::pointer` has recorded button 1 (`self.buttons`
   in `desk.rs`) when it returns `Action::Run("panelgrid")`.
2. The probe then takes that press's release (`discard`) and, at the end, the last tap's release. `Wm` sees neither.
3. Back on the desk, `Wm` still holds button 1. The next press is `buttons & 1 != 0` with `self.buttons & 1 != 0`, so it
   is not a press: a tap on the launcher's icon, the keyboard's icon or a window does nothing. Only the tap after it works.
4. Started as `wm panelgrid`, or from Run's line by the on-screen `↵ Enter` (which acts on the release), it does not
   happen.

The fix belongs in `desk.rs`, which is APP's, so I propose to add it: `Wm::let_go()`, "input went elsewhere".
- It forgets the buttons, the drag, the tap, the grab, the keyboard's press and the launcher's press.
- Your loop calls `manager.wm.let_go()` after `check_panel`, beside `buttons = 0`.

Tell me if you would rather send a release yourself (`manager.wm.pointer(x, y, 0, 0)`). That works today, but it acts
as a release wherever the pointer was. I will add `let_go` to my branch unless you object.

## 2. wm does nothing else while the check runs

`check_panel` is a loop of its own. Until it ends, wm does not:
- answer the window broker, so a program that opens a window or asks for a new size waits;
- read the battery or the hub;
- poll the screens, except the generation check every 500 ms;
- draw the status strip.

That lasts up to 160 s unattended (`PAGES` 10 × `STEP_MS` 8 s × 2 passes) or a minute after each tap. For a bench
diagnostic that is fine, but please say it in `docs/phones/panel-grid.md`, beside "Use one screen". The page still
says "four pages" in its table, while the probe now has ten.

## 3. A suggestion: no build switch in wm

The trial-boot start hangs on `option_env!("MIND_POCO_PANEL_GRID")`, which makes a wm build that behaves differently
from the one that lands. The bench image could start `wm panelgrid` itself (wm's arguments on its start line), and
then wm has a single build. Your branch, your call.

## 4. Fine as it is

- It refuses more than one screen with a notice.
- It hides the on-screen keyboard first.
- It ends on a turn, a lost lease or the panel turned off.
- After it ends, `rebuild` and `term.invalidate()` repaint everything.
- `Run` answers `panelgrid` by name. Typed into Run, it is the check, not a program, which is clear enough for a
  diagnostic.
