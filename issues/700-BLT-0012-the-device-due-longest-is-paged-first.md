# 700-BLT-0012 — The device due longest is paged first: one listed after an asleep LE mouse is not starved

**Type:** library (`bt_host`) · **Owner:** `BLT` · **Priority:** P1 · **Status:** open (2026-11-28) · **Blocked by:** — · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-6.1, MC-12.1

## Problem

On the Ryzen on 2026-11-28 the maintainer's Apple keyboard was listed third, after the speaker (switched off) and the MX
Vertical (LE, asleep). It was never paged. The stack picked the first device in the list's order whose next try was due:
- the speaker's page took 5 s and failed;
- by then the mouse's next try, set 2 s after its last 30 s LE wait, was due again, so the mouse went next;
- after the mouse's 30 s, the speaker's 15 s were over, so the speaker went next;
- and so on, round after round.

The keyboard was paged at once only when it was listed first ([700-BLT-0008](../issues-done/700-BLT-0008-classic-hid-host.done)'s run).

## Plan

Of the devices due, page the one whose next try came first, which is the one that has waited longest. The list's
order breaks ties, so a fresh start still pages in the list's order.

## Acceptance criteria

- [ ] Host case (`bt_host/tests/le.rs`), the Ryzen's list and timings: a speaker whose pages fail after 5 s, an asleep LE mouse, then a keyboard. The keyboard is paged among the first three pages and again later, and the speaker and the mouse keep their turns.
- [ ] The case fails with the old choice, the first due in the list's order (a mutation check).
- [ ] `bt_host`'s suites and all of `scripts/host_tests.sh` pass.
- [ ] On the Ryzen (MC-12.1): a device listed after the asleep mouse is paged within a minute.

## Related

- [700-BLT-0008](../issues-done/700-BLT-0008-classic-hid-host.done), [700-BLT-0011](700-BLT-0011-quiet-reconnect-tries.md).
