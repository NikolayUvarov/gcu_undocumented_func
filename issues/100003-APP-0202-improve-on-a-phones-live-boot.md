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

## Related

- [100003](100003-mind-hub-requests-conversation-check-and-updates.md), [100003-APP-0151](../issues-done/100003-APP-0151-improve-on-mind-core.done), [100003-APP-0163](../issues-done/100003-APP-0163-improve-in-a-window-of-its-own.done), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md).
