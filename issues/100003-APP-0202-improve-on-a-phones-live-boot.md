# 100003-APP-0202 — `improve` on a phone's live boot: what it must write, said plainly where it cannot, and its window by touch

**Type:** tools (`improve/`) · **Owner:** tools track (`APP`) · **Priority:** P1 (P2 until 2026-12-16, raised for [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md)) · **Status:** open (2026-12-16) · **Blocked by:** — (a writable place on a live boot is UPD's and STO's) · **Asked by:** MOB, for the maintainer (`APP/2026-12-13T1206Z-MOB-the-phone-wm-touch-mode-safe-areas-and-improve.md`, point 3) · **Roadmap:** 100003, 100005 · **Constitution:** MC-3.1, MC-12.3

## Problem

The maintainer's first priority for the phone is to send requests to MIND Hub and receive updates from it, with `improve register`, `new`, `list`, `watch` and `improve window` working as on a PC. A live phone boot has `data/` read-only. `improve` writes in three places today:

- its key, made once by `improve setup` and kept in `keystore` (`SLOT_SECRETS`);
- the hub's address and pins, in its own directory (`SLOT_OWN`);
- `data/improve/waiting`, for the shell's notice and `wm`'s mark (100003-APP-0153).

Without a writable `data/`, its key would be new at each boot, so the hub would see a new device each time, waiting for the admin again.

## Plan

1. **What it needs, said once.** On a boot where any of the three cannot be written, `improve` says which, and that a registration made on this boot will not outlive it. It never pretends to have kept it (MC-12.3).
2. **Where it can keep them.** Together with UPD and STO: a writable place a live boot has (the store, or a partition kept for the user), and `keystore`'s own persistence there. Until one exists, `improve` works for the session on a key held in memory, said so.
3. **Its window by touch** at 720 × 1650 and 1650 × 720: lines wrapped to the width (it already wraps), choices reachable by a tap, with [100005-APP-0197](100005-APP-0197-wms-touch-mode.md)'s on-screen keyboard for the text.
4. **No mouse assumed:** every action has a key and a tap.
5. **A new request from the window** (the maintainer's report on POCO release 21, [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md), 2026-12-16).
   - A form with the kind, the title, the text and the visibility, checked as `improve new` checks them (`improve/proto/src/form.rs`).
   - It is typed on a keyboard or the on-screen one, and sent only by an explicit Submit.
   - With no hub reachable, it is kept as a draft on the device and said to be one, not a request sent (MC-12.3).
   - A failed send says why and keeps the form.
   - A sent request shows the number the hub gave it.

## Acceptance criteria

- A QEMU check on a boot with `data/` read-only: `improve setup` and `register` say what cannot be kept, and the session still sends a request to a test hub (`tools/mindhub` on the host).
- Host tests of its window at both phone sizes, the new request's form among them: each field checked as `improve new` checks it, the draft, a failed send and the number given back.
- A QEMU check of the form against a local hub (`tools/mindhub`) at 720 × 1650 and 1650 × 720: a request sent and its number shown; with the hub stopped, the draft kept and not called sent. No request reaches a real hub.
- The phone: MOB's run once its network is up, recorded apart.

## Progress

- **2026-12-16: item 5, a new request from the window,** in `improve/app/src/newform.rs`, `window.rs` and `main.rs` ([docs/hub/improve.md](../docs/hub/improve.md), section 5, version 6).
  - `n` in the list opens a form: the kind and the visibility chosen by ←→ or Space, the title and the text typed (Enter ends a line in the text), Tab, Shift+Tab and ↑↓ between the fields. Typing stops at the title's 120 characters and the text's 8 KiB.
  - It is sent only by Enter on `[ Submit ]`, after improve/proto's `form::Request::check`, the check `improve new`'s form takes, within the bounds every band shares; a refusal names the field and chooses it. A band's own bounds the hub checks.
  - Filed: `Filed as request #N`, the request opened. Refused by the hub: `Not sent:` and why, the form kept.
  - The hub not reached, or its answer not read: kept as a draft (`improve draft 1`, with its client's ID, so that a send again files it once) in `improve`'s own directory, and said not sent. Esc keeps it the same way; `[ Drop ]` drops it. Where the directory cannot be written, the form lasts in the window only, and the status line says so (MC-12.3). The window opened again says a draft waits.
  - The form lays its labels above their values under 40 columns.
  - Not done: taps on its rows (item 3, with [100005-APP-0197](100005-APP-0197-wms-touch-mode.md)'s gestures) and the on-screen keyboard (0197, item 5); the QEMU check at 720 x 1650 and 1650 x 720 (waits for a phone-sized mode in QEMU, [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md)).
  - Evidence: QEMU (TCG, x86-64, in this session's container), 2026-12-16, the `hub` suite's new check (also `--suites hubwindow`), at QEMU's 1280 x 800 with a local `tools/mindhub` on the host: a request typed in `improve window` in `wm` and filed by Submit, `Filed as request #1` shown and its title at the hub; a second refused by band 0's one request a day, the form kept and not called sent; with the hub stopped, kept as a draft and said not sent; the window opened again read the draft back, and Drop dropped it; one request at the hub. Host tests: `tests/improve_host.rs`, 12 tests, pass (`new_request_tests`: a request typed, checked and submitted; each field checked as `improve new` checks it; a draft kept, read back, left and dropped; the form on a phone's grid in both turns). Not tested yet: phone sizes in QEMU.
- **2026-12-23: item 3, the window by touch, and item 4 for the window,** in `improve/app/src/window.rs`, `newform.rs` and `main.rs` ([docs/hub/improve.md](../docs/hub/improve.md), section 5, version 7).
  - `improve window` now takes the pointer's events as well as keys. A tap is a press let go on the cell where it went down; it does what its place does:
    - in the list, a request's row opens it;
    - on the bottom rows, a key's name or its words press that key (`n new`, `Esc back`, `a answer #2`, `Enter send`, `Tab next`); ↑ ↓ ← → are a key each;
    - in the form, a field's label or value chooses it, a choice's `<` turns it back and the rest of it on, and `[ Submit ]` and `[ Drop ]` act as Enter on them.
  - So every action of the window has a tap as well as a key (item 4, for the window; the console commands keep their keys).
  - The keys take as many rows as they need, so none is cut at a narrow window's edge; before, a request's keys were cut at 40 columns.
  - A move with the button down scrolls the list or the request by the rows moved, and is no tap. That is what `wm`'s touch mode gives the window for a finger's swipe on it ([100005-APP-0197](100005-APP-0197-wms-touch-mode.md), item 4). The wheel scrolls three rows a step. In the list the choice stays on the rows shown, which stay where a drag left them until a key moves the choice off them.
  - The text is typed on a keyboard or `wm`'s on-screen one (0197, item 5): `improve` needs nothing of its own for that.
  - **Host tests** (`tests/improve_host.rs`): 15 pass on this cloud container (x86-64 Linux host, `rustc --edition=2021 -C debug-assertions=on --test`), 3 of them new:
    - taps on a row, the status line, each key the list's and a request's rows name, ↑ and ↓, and the typed line's Backspace and Enter;
    - a drag of the list and of a request, a move within a cell still a tap, a drag back where it began no tap, and the wheel within the list's ends;
    - the form by taps at 72 × 14 and at 30 × 24, where labels stand above their values: the kind turned both ways, the title chosen and typed, Submit with no text refused and the text chosen, the visibility turned, `Tab next`, Submit and Drop.
    - The request test now expects its keys on three rows at 40 columns.
  - **QEMU** (TCG, x86-64, 4 CPUs, OVMF, this cloud container; an image built from this change's code): the `hubwindow` check, now with QEMU's VirtIO tablet, rc 0. The second request is reached by clicks: a request's row opened it, `Esc back` went back, `n new` opened the form, the title's label chose the title and `[ Submit ]` sent it. The hub refused it by band 0's bound as before. At 1280 × 800 `wm` is not in touch mode, so the clicks reach `improve` as they come: this checks `improve`'s taps, not `wm`'s gestures, which 0197's own checks cover.
  - **Not done:** the check at 720 × 1650 and 1650 × 720 in QEMU (it waits for a phone-sized mode, [100005-APP-0204](100005-APP-0204-wms-scale-on-a-phone.md)), and the phone. The window's rows are one cell high, as `improve` cannot know it is in touch mode; how well a finger hits them on the POCO is for MOB's run.

## Related

- [100003](100003-mind-hub-requests-conversation-check-and-updates.md), [100003-APP-0151](../issues-done/100003-APP-0151-improve-on-mind-core.done), [100003-APP-0163](../issues-done/100003-APP-0163-improve-in-a-window-of-its-own.done), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md).
