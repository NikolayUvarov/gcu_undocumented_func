# 310-STO-0068 — A store of another layout written again on its own machine, at a person's word

**Type:** storage · **Owner:** `STO` · **Priority:** P2 · **Status:** proposed (2026-12-30), for the maintainer's word · **Blocked by:** — · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B / 310 · **Constitution:** MC-4.13, MC-9.3, MC-12.4

Everything below is a plan, not a guarantee (MC-12.3).

## Problem

- Layout 5 ([310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) refuses a store of layout 4 by name and leaves it as it is. By the maintainer's decision of 2026-12-21 such a store is written again by hand.
- **On the machine itself there is no way to do that.** `blockstore` makes a store only on a blank medium. No program and no command of the shell blanks one. What is left is to write the disk from another computer (`scripts/make_usb_image.py`).
- A remote machine's disk cannot be taken out. After an update to layout 5 it would run without a store until someone comes to it: the updater keeps no release there (351-UPD-0033), and what programs keep in the store does not open.

## Proposal

1. **`blockstore.wit`:** a request `renew` that names the layout it destroys (`renew(4)`).
   - It is accepted from the badge that recovers a store (`BADGE_RECOVER`), never through a domain's client.
   - Only while no store is mounted, and only for the reason that the medium holds a store of exactly the layout named. A mounted store, a foreign medium, a store whose key is missing and a damaged superblock are refused, and nothing is written.
2. **The order of the writes:** every sector after the superblock is blanked and flushed, then the new superblock is written and flushed. A power cut before that leaves a store of the old layout, refused by name as before, and the request can be made again.
3. **`blocks renew`** says what is lost, asks for the layout's number to be typed, and prints the time it took. The service logs who asked and what was there.
4. **Not converted, only written again.** To keep named objects, a person exports them while the release of the old layout still runs (`blocks export`) and imports them afterwards.
5. **Never by itself:** neither the updater nor `init` calls it.

## Open questions

- Whether layout 5 waits for this. STO recommends that it does: then a machine that no one can reach gets its store back over the console it is managed by.
- The old volume key, if `keystore` keeps it: dropped with the store, or left until its owner removes it.

## Acceptance criteria

- [ ] Host: a store of another layout is written again and mounts empty; each refusal above writes nothing; a cut at any write, on a drive with a write cache too, leaves the old store refused by name or the new one whole.
- [ ] QEMU, x86 and aarch64: a disk with a store of layout 4 is refused, written again by `blocks renew`, and mounts after it without a restart and after one.
- [ ] `docs/storage` has the steps for a person, with the export before and the import after.

## Related

- [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md): layout 5.
- [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md): the updater's guard.
- [801](801-the-bench-stays-manageable.md): machines that must stay reachable.
