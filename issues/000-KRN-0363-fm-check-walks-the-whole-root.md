# 000-KRN-0363 — `fm_check` walks the whole root: round 234's aarch64 root has more than 120 entries before `top.elf`

**Type:** tests (`tests/qemu_smoke.py`) · **Owner:** `KRN` (as the integrator; the check is APP's, 265's `fm`, and APP may revise it) · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 234's candidate (0d19b0dac228) failed `aarch64: tools` on x32, alone too.
- **What failed.** `fm_check` presses Down in `fm /` until the cursor is on `top.elf`, at most 120 times ("about 80 now"). The cursor stopped at `sysmon.elf` after 120 presses and the check raised `top.elf not reached`.
- **Why now.** The root of aarch64's boot volume holds every program and service with their data files. The round's requests added programs (`agent`, `msg`, `msgd`, `mail`, `mast`, `ask`, `mgit`, `tgtxt`, MOB's GMAC driver among them), and the entries before `top.elf` passed 120. x86's root has fewer and passed.
- **Why the first run did not show it.** The group's first run failed earlier, in `telnet_check` (the lease race recorded in `issues/requests-APP.md`). The rerun passed that and reached `fm_check`.

It is not those requests' code: a request may add a program. The check's bound was set for the root of its day.

## Plan

`fm_check` presses Down until the cursor is on `top.elf`, however many entries come before it. It fails at once, naming the last entry, when the cursor stops moving at the end of the list. Its other checks stay as they are.

## Acceptance criteria

- [ ] `aarch64: tools` and `x86: keys, shell, tools` pass in a landing gate with round 234's requests.

## Related

- 000-UPD-0060 and 000-KRN-0362: round 233's two fixture limits of the same kind.
- `issues/requests-APP.md`: the telnet check's wait for the lease, the group's other failure.
