# 100005-STO-0066 — A mount says where it found damage and which versions lack a block, for the POCO's lost records

**Type:** storage, a hardware investigation · **Owner:** `STO` · **Priority:** P1 · **Status:** in progress (2026-12-30: the code and its host tests on `claude/STO-fixes`, QEMU to run) · **Blocked by:** for the cause, the [request to DRV](requests-DRV.md#a-cards-status-after-a-write-is-not-read-sto-2026-12-30) and a run on the phone (MOB) · **Main task:** [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Roadmap:** B, H / 100005 · **Constitution:** MC-4.2, MC-4.8, MC-9.3, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-25, for [100005-MOB-0091](../issues-done/100005-MOB-0091-poco-kept-releases.done)

## Problem

- On the POCO, release 128 was pinned and the pin acknowledged. At the next boot the mount counted `CORRUPT=5 DAMAGED=9` where the boot before had counted 0 and 0, and a tree that reused 128's files was refused as `Incomplete` ([the record](../docs/boards/poco-c40-retention.md)).
- The mount before had found the log's end at sector 262139 of 262144, so the next put that needed more than the 5 sectors left ran a collection, and the blocks after it went into the room it made. This is read from the counts and the code; no log line says it.
- MOB asks how a read-only check tells a pinned release that lost blocks from a new write that failed, and asks for the same reuse near the end on a fixture.
- The mount's log gives two counts. It does not say where, what the records look like, or which pin or name lacks a block.

## Plan

1. **A mount says where.** The first 16 places it finds damaged: a record not whole, with how many blank sectors end it, or sectors neither blank nor a record's. A put writes a record into blank sectors, so blank ones at its end are those its write did not reach.
2. **And what lacks a block.** With damage, the pins and the names' kept versions are walked (their nodes, not their contents), and each that lacks a block is logged with that block's CID. A store without damage reads and logs nothing more.
3. **The reuse on a fixture** (`tests/blockstore_host.rs`): a medium nearly full of two pinned releases, the first let go, a third put where the collection made room, pinned.
   - The machine stopped at every write and flush, the interrupted write torn.
   - One write lost though the device answered that it was done.
4. **The driver**: what the card says after a write, asked of DRV.
5. **On the phone** (MOB): the new lines of the next boot, read-only, and their sectors against multiples of 32 (below).

## What is known (2026-12-30)

**On the fixture**, whose device keeps a sector whole or not at all:
- **A stop cannot give the POCO's counts.** Over 38 writes and flushes, each stopped with 0, 1, 2, 16 or 32 sectors of the interrupted write on the medium (190 stops), a mount found one record not whole at most and no damaged sector, and every acknowledged pin was whole.
- **A write lost behind an answer of "done" gives their kind.** Over the 18 writes, each lost after 0 to 32 sectors, the pin was acknowledged and its release not whole at the next mount. The mount then found one place at most for each lost write: a record not whole, sectors of no record (a collection's zeros that did not arrive), or nothing at all when no sector of a record arrived.
- **The collector on a fragmented medium, with the updater's own trees** (MOB's question of 2026-12-29). 60 updates one after another, as the updater makes them: every pin but the newest let go, 40 files of up to three chunks put, two thirds of them new each time, the tree of `updater/src/kept.rs`, its pin. The medium held up to 89 blank runs between records and 24 to 30 collections ran. Every mount found no damage and every pinned release read back byte for byte, also with room to remember only 8 runs. With 20 of the updates cut at a write, a mount found one unfinished record at most. A collector that forgets one pin, or leaves the last sector of a record, fails this test.
- So 5 records and 9 sectors in one boot need several lost writes, or a medium that changed what it held. The fixture does not say which, and says nothing about a real card (MC-12.1).

**In the driver** (`sunxi_mmc` on `main` 782d19f08b, read, not run on a card):
- A write of several sectors is CMD25, its data, then CMD12. `sdhci.rs` (`run`) checks that CMD12 got a response and drops its contents, and `card::write` checks only the status CMD25 answered before the data. No CMD13 (SEND_STATUS) is sent anywhere in the driver.
- So an error the card reports only at the end of a write (ECC, controller, general error) is answered as done, and the store acknowledges the block.
- Linux 6.12 (`drivers/mmc/core/block.c`, `mmc_blk_status_error`; GPL-2.0, read for the facts) fails a request when CMD25's response, CMD12's response or the status CMD13 returns after it has an error bit, and a write also when the card is not ready for data.
- Whether the POCO's card ever reported one is not known: nothing logs it. What Linux and U-Boot check, with the sources: [knowledge/62](../knowledge/62-an-sd-cards-status-after-a-write.md).

**On the card, from MOB's sector records** (`docs/boards/poco-c40-journal.md` on `fast-test` at a5ae51184: "Localising the divergent sectors" and "A148 in the reader"). The ranges are MOB's; the arithmetic and what it suggests are ours:

| Damage | Range (absolute sectors) | Starts at a multiple of 32 |
|---|---|---|
| The FATs of the first card, 2026-12-26 | 64–95, 288–319, 352–383 (all `0xFF` but one sector) | yes, all three, each 32 sectors long |
| Two radio files on the second card, 2026-12-29 | from 101952 to 102475 at least; the end is not known, as the last file ends there | yes |

- 32 sectors are 16 KiB. The boot volume starts at sector 63 and its clusters of 16 sectors at 600, so no cluster starts at a multiple of 32, or of 16. The radio files' damage starts in the middle of one.
- The range 288–319 holds the end of the first table and the start of the second.
- So the damage follows the card's own addresses, not the file system's. That is what a card's lost internal pages would look like, and `0xFF` is what erased flash reads as. A program writing to a wrong address would have to hit such a boundary each time.
- This is an inference from four ranges on two cards. It is not shown, and it does not say what makes a card lose them. No write of ours to those files is known.
- **It can be checked on the store.** Its partition starts at sector 1163264, a multiple of 128, so the sector numbers in the new mount lines keep the card's alignment. Damage that starts or ends at multiples of 32 would be the same kind; damage at the records' own edges would be writes of the store's that were lost.

**In the store**, the collection's order is as intended, by reading: the block leaves the index, then its record is erased, and only then is its room given to a put.

## Acceptance criteria

- [x] The reuse near the medium's end on a fixture: a stop at any write, and a lost write, with what each leaves; many updates on a fragmented medium.
- [ ] The `storefaults` suite on x86 and aarch64 checks the new lines for a changed chunk, a changed name record and a changed frame.
- [ ] `docs/storage` says what the lines mean and what they do not tell.
- [ ] DRV has the driver's part.
- [ ] MOB has what to read on the phone.

The cause on the POCO is not a criterion here: it needs the driver's change and the phone.

## Related

[POCO's retention record](../docs/boards/poco-c40-retention.md), [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md) (the FATs of a POCO's card that came apart), [309-STO-0025](../issues-done/309-STO-0025-scrub.done) (the scrub), [100005-UPD-0064](../issues-done/100005-UPD-0064-a-kept-release-with-a-lost-file-is-put-again.done) (a kept release with a lost file put again).
