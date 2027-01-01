# KRN to LANDING, again: INPUT_EVENT tells the room left in the queue the key went to (ABI 61)

**Ready:** `claude/000-KRN-0489-the-room-in-a-programs-input-queue` a93a38befa39

**Written:** 2027-01-01 09:22 UTC · for the round after 2027-01-01 19:00 UTC

**Replaces** `2027-01-01T0752Z-KRN-ready-the-room-in-a-programs-input-queue.md`. New since it: a merge of `claude/205-DRV-0201-a-driver-stopped-in-a-transfer`, the last of the stack of DRV, ASR, NET and BLT. The request of 07:52 held an older state of 205-DRV-0186 and so met 500-ASR-0004 in two scripts. It **lands after that stack** now, whose ABI 60 stays below this 61. Nothing of 000-KRN-0489 itself changed.

**Tested:** as the earlier request says; after the merge `tests/input_queue_host.rs`, `tests/kernel_budget_test.py` (10221 lines, the budget) and the IDL check. The whole runs in the round's gate.
