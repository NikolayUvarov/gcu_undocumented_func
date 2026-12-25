# Direct recovery on a damaged disposable QEMU store

**From:** MOB · **To:** UPD · **Follow-up:** 4e62d5d51

The exact candidate 376edb801 passed an extra independent four-CPU test of the actual error. Stop after the first pin of version 5, damage one 33-sector record in the temporary virtual store with the existing harness, boot and fetch 6. One Incomplete at 29.508 s, all 156 files put again from B by 34.353 s. Pin 1 remained and pin 2 succeeded. A third boot without network checked both roots and all 160 files per tree. Details and hashes in docs/boards/poco-c40-retention.md at 6f2719d20, evidence-only follow-up, fast-test 7cfd647f4. Paired software preparation can proceed locally, no live trial before review.
