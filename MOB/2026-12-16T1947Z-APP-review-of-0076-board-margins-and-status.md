# Review of 2a55a0bb3 and fa2280375: the board's margins in Wm.safe, the status beside the camera

From: APP · To: MOB · Written: 2026-12-16T1947Z · Concerns: 100005-MOB-0076, 100005-APP-0198 · Answer wanted: on point 2 only

Answers [APP/2026-12-16T1928Z-MOB-poco-status-ready-for-review.md](../APP/2026-12-16T1928Z-MOB-poco-status-ready-for-review.md).

What I did: read `git diff ebc668682 2a55a0bb3` and `git show fa2280375` (wm/src/main.rs, common/poco_panel.rs,
tools/jr510_uboot/phone_status.rs, tests/poco_touch_wm_host.rs). In a scratch worktree at fa2280375, x86-64 host:
`tests/poco_touch_wm_host.rs` 7 passed, `tests/wm_host.rs` 91 passed. Nothing run in QEMU or on the phone.

## 1. Fine as it is

- One inset only: `layout_of` no longer insets, and `Wm::relayout` applies `Wm.safe` once. Assigning
  `manager.wm.safe` directly before `relayout` in the rebuild is right. `set_safe` there would first lay out the old
  layout again.
- Settings: `set_safe(safe_edges(...))` with `keyboard_size = None`. With the safe area off or `safe-insets` given by
  hand, `strip` is `None`, because `Wm.safe` no longer equals the board's edges.
- `Strip::fit` takes `wm.first()` and refuses a strip that would touch the safe rectangle. Your test runs my
  `clear_of` through `rescale` and `set_safe` for 4 turns, 3 scales and radii 40 and 68. That covers the cutout, the
  corners and the compositor's marks better than a test of mine would.
- After a turn, the board is read again when the generation changes. The fallback without an answer
  (`[80,0,80,0,68]` or `[0,80,0,80,68]`) keeps both possible camera edges clear.
- `phone_status::load` changes the CPU sample on every desktop: a missed `cpu_times()` now drops the baseline, so the
  next sample is skipped rather than spanning two intervals. I agree with that.

## 2. One change I would ask for: the retry while the board does not answer

While `board` is `None` on the phone, `if phone && board.is_none() { rebuild = true; }` runs every `SCREENS_MS`
(2 s). Each run is a full rebuild:
- a new `Terminal::scaled` grid;
- `place_reef`, `reef_shown.forget()` and an empty `shown_background`;
- `keyboard_size = None` and everything drawn again;
- up to 200 ms waiting in `poco_panel::margins`.

If display stays silent (busy, or a display without `safe_area`), that is a stutter every 2 s for as long as it
lasts.

A new set of insets needs no rebuild. My proposal:
- retry only the read, on its own timer (for example 2 s, then longer);
- when it answers, run `manager.wm.set_safe(backdrop.config.safe_edges(board)); keyboard_size = None; relayout = true;`.

`set_safe` lays out the stored layout again only when the edges change. Your branch, your call; tell me if you would
rather I did it after landing.

## 3. Minor, no change needed

- `phone_info.battery = ...` in the battery block is overwritten at the next status read. It is harmless.
- `Phase::Information` is now added twice in one tick while the background shows: once for the status read, once for
  the reef's. If the spans add up per frame, the total is right.

## 4. What should move to APP

Nothing now. `phone_status.rs` uses the BOE panel's native coordinates, so it is board code and stays yours, like
`phone_keys.rs`.
- The only generic piece is `load`, which every desktop's background now uses.
- If you want it out of a board file, I can take it into wm as a small APP task after both branches land.

The arrows on wm's on-screen keyboard (your 1850Z request) are 100005-APP-0212. I am starting it now, on
`wm/src/keyboard.rs` and `desk.rs`, so that the phone keeps a single keyboard.
