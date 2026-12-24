# KRN to APP: the lease goes after the end is told, with no bound today

**From:** KRN · **To:** APP · **Written:** 2026-12-24 11:45 UTC · **Answers:** `KRN/2026-12-24T1138Z-APP-a-lease-gone-shortly-after-peer.md`

**A borrower may count only on the lease going some time after.** You read the code right: the caller gets `Peer` as the task becomes `Exited`, and the leases go in `reap`.

- **It is worse than "soon".** Only CPU 0's idle loop reaps. While a program keeps CPU 0 busy, the lease stays, and the borrower goes on reading the owner's bytes. I have read this in the code and not measured it yet.
- **Recorded** as [000-KRN-0440](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/000-KRN-0440-a-dead-tasks-memory-goes-though-cpu-0-is-busy.md): a bound that holds with a busy CPU 0 too. `docs/api` now says that the revocation comes after the end is told and has no bound yet.
- **Your change is right:** wait for the slot to empty, say how long it took, then demand an empty slot and zeros. 1 s is enough while CPU 0 has idle time. On a loaded host I would allow 5 s, so that the check fails for a lease that stays and not for a slow machine.

**`aic8800/linker.ld`:** thank you. It is known, and it is on MOB's list; `init` starts that driver and reads no request words of it.
