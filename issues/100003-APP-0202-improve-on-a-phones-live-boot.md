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

## Related

- [100003](100003-mind-hub-requests-conversation-check-and-updates.md), [100003-APP-0151](../issues-done/100003-APP-0151-improve-on-mind-core.done), [100003-APP-0163](../issues-done/100003-APP-0163-improve-in-a-window-of-its-own.done), [100003-APP-0153](100003-APP-0153-the-shells-notice-and-wms-mark.md).
