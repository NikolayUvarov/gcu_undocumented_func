# 100004-LNK-0053 — `link`: a missing name answers NOT_FOUND, and a volume it cannot write says so

**Type:** service (`link`) · **Owner:** `LNK` · **Priority:** P3 · **Status:** open (2026-11-29) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1

## Problem

On 2026-11-29, on both Orange Pi boards, the cards were read-only and had no `data/link/` (`[INIT] link: NO FILES IN data/link (NotFound)`). This is 100004-MOB-0004's progress.
- `GET_OPEN` and `STAT` of a missing name answered IO (3); the protocol names NOT_FOUND (1) for that.
- `LIST` and `PUT` answered IO (3) as well. So an operator cannot tell a missing name from a failing disk, or from a volume that cannot be written.

## Plan

1. A missing name, and a missing `data/link/`, answer NOT_FOUND.
2. A write to a read-only volume answers a refusal that says so, in the line's error text: `read-only volume`.
3. Host tests in `link`'s own tests, against a read-only stand-in volume.

## Acceptance criteria

- [ ] Host cases: NOT_FOUND for a missing name and a missing directory; the read-only refusal for `PUT`, `MKDIR` and `DELETE`.
- [ ] On a board with a read-only card (MC-12.1): `get` and `stat` of a missing name say NOT_FOUND, and `put` says the volume is read-only.

## Related

[100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md), [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md) (the card's writes), [100004-LNK-0052](100004-LNK-0052-effector485-notices-a-boards-reboot-and-keeps-out-of-its-firmware.md).
