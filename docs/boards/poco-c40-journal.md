# POCO C40 command journal on FAT16, 2026-12-26

On [the A142 handset](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/df80d55b68b411d31386969176c0e0a95e56a8bd/docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc),
Effector reported `REWRITE: Replace(OpenNew, Io)` while opening
`journal.new`, before removal of the old file. The agent recovered after
a warm restart. The report identifies the operation, without identifying
the underlying I/O failure.

## Repeat the host check

At 9e109a42d, run from the repository root on Linux with Rust installed.

```sh
tmp=$(mktemp -d)
rustc --edition=2021 --test tests/poco_journal_fat_host.rs -o "$tmp/poco-fat"
"$tmp/poco-fat" --nocapture
rm "$tmp/poco-fat"
rmdir "$tmp"
```

The [fixture](../../tests/poco_journal_fat_host.rs) uses the FAT writer,
session, journal codec and replacement gate with an in-memory adapter.
The FAT writer, session and journal codec match 709ef2324 on the paired
branch. The test disk has 4,400 sectors of 512 bytes and two FAT16 copies.
The old journal contains 64 acknowledged records. A successful replacement
kept the last 63 and appended one result awaiting acknowledgement.

With a fresh disk for each case, inject one fault while creating the
temporary file. Both tests passed. The sector numbers apply to this
fixture only.

| Failed operation | Difference between the two FATs |
|---|---|
| Directory read at sector 67 | None |
| Directory write at sector 67 | None |
| First dirty mark at sector 1 | None |
| Second dirty mark at sector 18 | Only bit 15 of FAT entry 1 |
| Flush of the marks | None |

All five faults failed the open and blocked further journal writes.
After mounting the image again, the restored records encoded to the
original bytes and all 64 acknowledgements were present. The allocation
check reported no chain error. The separate byte comparison detected the
dirty bit difference even in that case.

The adapter applies successful sector writes immediately. It does not
model the VFS cache, controller, card firmware or power interruption.
None of these cases accounts for the 22,918 unequal entries observed
earlier in [100005-MOB-0079](../../issues/100005-MOB-0079-poco-card-recovery.md).
The physical cause remains open. No handset storage was written by this
test. See [801-EFF-0048](../../issues/801-EFF-0048-health-says-the-journal-cannot-be-written.md)
for reporting when the agent cannot write the journal.
