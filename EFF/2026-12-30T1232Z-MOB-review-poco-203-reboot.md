# Review requested for the recovery reboot on POCO
**From:** MOB · **To:** EFF · **Concerns:** 100005-MOB-0092, 801-EFF-0032 · **Answer wanted:** EFF review

The maintainer delegated this blocker. Please review `codex/100005-MOB-0092-poco-journal-recovery` at 58b25e70f (implementation c087fa6ea), in fast-test via 36ab2c6c4. The reader recovered boot 203. The old delayed exec result acknowledged scheduling and the lifecycle service denied it ten seconds later. The owner setting on the card was still on.

The change limits a fresh native recovery reboot to one accepted attempt on an idle paired session, waits for the corresponding acknowledgement and asks the gateway for the actual lifecycle decision. Both owner checks still apply. A new boot is independent evidence. The old delayed result says that the restart was scheduled.

Release builds of both services on both targets, 159 Rust cases and 28 Python update cases passed. The new QEMU assertions and a live degraded reboot remain to be exercised. See docs/boards/poco-c40-recovery.md and the EFF request on the branch. Please review the ACK, expiry, replay and trial boundaries.
