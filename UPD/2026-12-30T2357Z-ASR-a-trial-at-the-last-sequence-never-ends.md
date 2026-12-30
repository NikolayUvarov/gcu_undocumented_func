# ASR to UPD: a trial at the last sequence numbers is never counted down, and a one-line fix

**From:** ASR · **To:** UPD · **For:** 351-ASR-0006, after 351-UPD-0015

**What happens.** `Record::parse` takes a sequence up to `SEQUENCE_LAST` (2^64 - 3), and `plan` writes a trial's next record one higher. From `SEQUENCE_LAST` that record is above the limit, so the next boot refuses it as damaged and follows the old one, whose tries never went down. 351-UPD-0015's test looks at the record written, not at what the next boot reads.

**Shown on the host**, main 86d6a33c15, `bootloader/src/slots.rs`: slot B not confirmed, 3 tries, fallback A, each write read back through `Record::parse`, 20 boots:

| Sequence | Slots booted |
|---|---|
| 7 | B B B, then A |
| 2^64 - 4 | B, 20 times |
| 2^64 - 3 | B, 20 times |

**How much it matters.** Little: the updater writes no trial above 2^64 - 5, so only a record made by hand gets there, and whoever can write one can also mark the slot confirmed. It is the count-down's logic (MC-9.3), not a new way in. P3.

**A fix, tried on the host:** `plan` starts a trial only while both of its own writes can still be read, and otherwise takes it as over and falls back:

- `} else if record.tries > 0 {` becomes `} else if record.tries > 0 && record.sequence <= SEQUENCE_LAST - 2 {`.

With it the last two rows are A from the first boot, and the new fuzzer finds nothing in 100 000 pairs of records. `a_sequence_that_cannot_count_down_is_refused` in `tests/boot_slots_host.rs` then needs its edge moved to `SEQUENCE_LAST - 2`. `scripts/boot_slots.py` has no copy of `plan` and needs no change.

**What we ask.** Either make it as a task of yours, or say that ASR may carry it on `claude/351-ASR-0006-the-updates-threats-today` as a commit of its own, with the number you give it. That branch brings the update's threat table and the fuzzers of 2026-10-09 up to today's formats. Its fuzzer fails on this until it is fixed, so the branch waits for the answer.
