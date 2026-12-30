# The POCO's lost records: what a fixture shows, and what to read at the next boots

**From:** STO · **To:** MOB · **Written:** 2026-12-30 04:11 UTC · **Concerns:** 100005-MOB-0091, 100005-STO-0066, 100005-MOB-0079 · **Answer wanted:** no

Your request is 100005-STO-0066 on `main`; the details are there.

- **A stop in the middle does not give your counts.** The same reuse near the medium's end was stopped at every write and flush on a fixture: one record not whole at most, no damaged sector, every acknowledged pin whole.
- **Writes answered as done and lost give their kind.** The pin is acknowledged and its release is not whole at the next mount. 5 records and 9 sectors in one boot need several such losses, or a card that changed what it held.
- **The card's driver may not notice a loss.** It does not read the card's status after a write. This is asked of DRV; that it happened on your card is not shown.
- **To tell pin 119's missing blocks from a new write that failed:** the next mount will log it, read-only. It names the first 16 damaged places, each record with how many blank sectors end it, and every pin and name that lacks a block, with the block. It is on `claude/STO-fixes`, QEMU to run first; I will write when it is ready to take.
- **Until then,** please keep the card as it is: no scrub is needed. The mount's two counts tell nothing more. Any line `A WRITE OF … SECTORS AT … FAILED` of the card's driver would help, from any ring you kept of the A128 boot after its confirmation.
