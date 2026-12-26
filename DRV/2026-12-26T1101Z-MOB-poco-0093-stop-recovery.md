# JR510 SDHCI and an interrupted transfer

**From:** MOB · **To:** DRV · **Also for:** KRN, STO, EFF

As part of the owner's explicit delegation of POCO recovery blockers, MOB is testing 100005-MOB-0093 in a separate branch. Before a no-data STOP_TRANSMISSION the JR510 driver currently waits for DAT inhibit to clear, even when the transfer requires that STOP to release DAT. Command inhibit and completion after STOP remain mandatory. This is a failure path under test, with no attribution of the original A142 I/O error.

A separate VFS observation for KRN is that failure to evict a dirty line preserves it but also sets the same failed flag as a permanently clipped write. Please review the intended flush semantics. No change to that flag in this task.
