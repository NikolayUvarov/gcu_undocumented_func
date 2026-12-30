# 310-STO-0068 — A store of another layout written again on its own machine, at a person's word

**Type:** storage · **Owner:** `STO` · **Priority:** P2 · **Status:** in progress (2026-12-30, the maintainer's word of that day: made before layout 5 lands) · **Blocked by:** — (it lands with 310-STO-0064) · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B / 310 · **Constitution:** MC-4.13, MC-9.3, MC-12.4

## Problem

- Layout 5 ([310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md)) refuses a store of layout 4 by name and leaves it as it is. By the maintainer's decision of 2026-12-21 such a store is written again by hand.
- **On the machine itself there is no way to do that.** `blockstore` makes a store only on a blank medium. No program and no command of the shell blanks one. What is left is to write the disk from another computer (`scripts/make_usb_image.py`).
- A remote machine's disk cannot be taken out. After an update to layout 5 it would run without a store until someone comes to it: the updater keeps no release there (351-UPD-0033), and what programs keep in the store does not open.

## What was proposed

1. **`blockstore.wit`:** a request `renew` that names the layout it destroys (`renew(4)`).
   - It is accepted from the badge that recovers a store (`BADGE_RECOVER`), never through a domain's client.
   - Only while no store is mounted, and only for the reason that the medium holds a store of exactly the layout named. A mounted store, a foreign medium, a store whose key is missing and a damaged superblock are refused, and nothing is written.
2. **The order of the writes:** every sector after the superblock is blanked and flushed, then the new superblock is written and flushed. A power cut before that leaves a store of the old layout, refused by name as before, and the request can be made again.
3. **`blocks renew`** (`recovery renew` since, see below) says what is lost, asks for the layout's number to be typed, and prints the time it took. The service logs who asked and what was there.
4. **Not converted, only written again.** To keep named objects, a person exports them while the release of the old layout still runs (`blocks export`) and imports them afterwards.
5. **Never by itself:** neither the updater nor `init` calls it.

## What was decided and made (2026-12-30)

- **Layout 5 waits for this:** the maintainer's word of 2026-12-30.
- **The command is `recovery renew <layout> [--copy]`, not `blocks renew`.** The right is `BADGE_RECOVER`, which the shell alone holds and lends for `REQUEST_RECOVER`, asking each time. With that request in `blocks` it would ask before every `blocks stat`. `recovery` asks for it already.
- **At the machine only.** A shell over SSH runs no programs, and the Effector applies no release of another layout (310-UPD-0066). So the update and this command are both given at the machine's screen or serial console. A machine that no one can reach at either is not helped by it, against what was hoped above.
- **The old volume key** is deleted from `keystore` once the new superblock is on the medium. `keystore` keeps at most 16 secrets of a service, and nothing else would free that place.
- **The copy** on the second medium is of the old layout too, so `--copy` does the same there.
- **The service's part,** STO's: `store::renew` in `blockstore/src/store.rs`, `blockstore.wit` 2.11, `fn empty` in `blockstore/src/main.rs`. The refusal of a store of another layout names the command.
- **The command's part,** in APP's directories (`recovery/`, the shell's question, `docs/tools`): [310-APP-0373](310-APP-0373-recovery-renews-a-store-of-another-layout.md), made here at APP's word (2026-12-30 13:23 UTC, read at b787c01838).

## Acceptance criteria

- [x] Host: a store of another layout is written again and mounts empty; each refusal above writes nothing; a cut at any write, on a drive with a write cache too, leaves the old store refused by name or the new one whole.
- [x] QEMU, x86 and aarch64: a disk with a store of layout 4 is refused, written again by `recovery renew`, and mounts after it without a restart and after one. **x86: passed** on 2026-12-30, `store_renew_check` and the whole `previous` suite, whose store the release before wrote; `recovery_key_check` with the shell's new question. **aarch64: passed** on 2026-12-30, `store_renew_check` and `recovery_key_check`; there the store was one this build wrote, its superblock changed to layout 4, as the `previous` suite was not run on aarch64. The `store` and `storefaults` suites passed whole with the command on both, x86 45 checks and aarch64 50 (1 skipped as x86's); on aarch64 the tree also held 311-STO-0069's change of `storefs`.
- [x] `docs/storage` has the steps for a person, with the export before and the import after.

## Related

- [310-STO-0064](310-STO-0064-the-index-kept-on-the-medium.md): layout 5.
- [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md): the updater's guard.
- [801](801-the-bench-stays-manageable.md): machines that must stay reachable.
