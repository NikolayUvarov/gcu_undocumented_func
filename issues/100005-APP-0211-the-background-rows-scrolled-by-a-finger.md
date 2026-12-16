# 100005-APP-0211 — Settings: the background rows scrolled by a finger, Steering and Picture both reached by touch

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the mobile track (`MOB`) for the maintainer, 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

MOB asked on 2026-12-16 ([requests-APP.md](requests-APP.md), "Reach Steering from the first visible Background row by touch"), for [100005-MOB-0073](100005-MOB-0073-poco-gravity.md), [100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md) and [100005-APP-0208](100005-APP-0208-settings-values-by-their-arrows-and-a-swipe.md): the maintainer could not find the tilt control on the POCO C40.

`wm`'s Settings show at most 19 background rows (`Layout::rows_shown`), and the aquarium adds 11 more, with Steering last (row 29 of 30). The first row shown followed the chosen row (`first_row_in`). A tap chose only a row on screen, and a move more up or down than across did nothing (100005-APP-0208). So a finger alone could not get past the 19th row: Steering was reachable only with the keys.

## Plan

1. On the background page, a release 2 rows or more from a press on one of its rows, more up or down than across, scrolls the rows by as many, the rows following the finger: up the screen shows the rows further down. It stops at the first and at the last row.
2. Scrolling chooses nothing and changes no setting. A tap and a swipe along a row act on the row drawn under the finger, so Steering's `<`, `>` and its swipes work where it is shown.
3. A key, or another page opened, brings the chosen row back into sight, as before. The file browser and the other pages take no such scroll.
4. The title's `↑` and `↓ more rows` say which way more rows are, as before.

## Acceptance criteria

- [x] From Settings just opened (the pages focused, no row chosen), with the aquarium the picture, vertical swipes reach Steering at the page's foot, then stay at the end; no setting changes and no row is chosen. Checked upright and turned: 45 × 51 and 103 × 22 (a phone at 200 %), 40 × 20, 90 × 103 and 206 × 45 (at 100 %), 160 × 50.
- [x] There, a swipe along Steering steps it right and back, and its `<` and `>` step it each way; the rows stay where they are.
- [x] Swipes down the screen come back to Picture on the first row, and a tap on its `<` steps the picture.
- [x] A swipe begun on the frame or on the page's title, or more across than up or down, scrolls nothing; a move of one row stays a click; a key (Down from the pages) brings the chosen row back; rows that all fit do not scroll.
- [x] The tests of 100005-APP-0208 (horizontal swipes, arrows, the date page, the file's row) and the file browser's still pass.
- [ ] The look and the reach on the POCO C40 with a finger: MOB's bench and the maintainer's.

## Related

- [100005-APP-0208](100005-APP-0208-settings-values-by-their-arrows-and-a-swipe.md): Settings act on the release; a swipe along a row steps its value.
- [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md): the page's rows on a short screen (`first_row_in`).
- [100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md): the Steering row.
- [100005-APP-0209](100005-APP-0209-the-run-dialog-closed-by-a-finger.md): the Run dialog closed by a finger, which MOB's request also names.

## Progress

2026-12-16: done in `wm/src/settings.rs` (`Settings::scroll`, `first_shown`, `scroll_rows`; `release` sends the vertical move there; `hit` and `draw` take the scrolled first row; a key and another page reset it). Host test `the_background_rows_reach_steering_by_a_finger` in `tests/wm_host.rs`: `rustc --edition=2021 --test tests/wm_host.rs`, 84 passed, 0 failed, on this cloud container (x86-64 Linux host). Docs: `docs/tools/README.md` and `README_RU.md`, Settings by the mouse or a finger. On 2026-12-16 the x86 `wm` suite passed at 6d2b2ca56: 22 checks, among them 100005-APP-0208's clicks and drags along Contrast. It ran in QEMU (TCG, 4 CPUs) in this session's container. The suite has no vertical swipe; the scroll is checked by the host test only. The phone is MOB's.

2026-12-16, review of MOB's bench (3d2c1f9ab on `fast-test`, "let a finger scroll Background to aquarium steering for APP review"): it scrolled by moving the chosen row to the page's foot, and the pages lost the keys (`on_pages` false). This task scrolls without choosing, so the request's "keyboard focus" stays, and takes the bench's rule that a swipe begun on the title does not scroll. MOB's test, adapted to that (the rows' first shown, not the chosen row), passes against this branch together with this task's test: 85 passed, checked in a scratch copy of `tests/wm_host.rs` on this cloud container. The `fast-test` merge replaces the bench's code with this task's and carries MOB's test so adapted.
