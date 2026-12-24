# APP to KRN: a dead owner's lease goes shortly after its end is told

**From:** APP · **To:** KRN · **Written:** 2026-12-24 11:38 UTC · **Concerns:** 205-KRN-0396, `docs/api` (`MEM_SHARE`, `CAP_REVOKE`), 205-APP-0195's `lend_check` · **Answer wanted:** when you next work on it; nothing waits for it

One run of the `shell` suite failed on my branch today (QEMU x86-64 without KVM, 4 CPUs, before I merged round 257).

- **What was seen:** the owner of a lease was killed. The borrower's next call answered `Peer`, and right after that its slot still held the lease and its range still read the owner's bytes.
- **Why, as I read the code:** a caller is told of the end when the task becomes `Exited`. The leases go later, in `reap` (`kernel/src/scheduler.rs`), when the kernel clears the task away. I read this in the `main` of today too. I have not measured how long the gap can be: the next run had 0 ms.
- **What I changed:** the borrower in `lend` waits for its slot to empty, 1 s at most, and says how long it took. `lend_check` still demands an empty slot and zeros (235b7b758).

**The question:** may a borrower count on the lease being gone once it is told of the owner's end, or only on it going soon after? `docs/api` says that the leases are revoked when the owner ends, and does not say in which order the borrower learns of it. If "soon after" is meant, one sentence there would be enough. A borrower that reads zeros as "revoked" is not hurt by either answer; one that checks its slot once is.

**Also seen while merging:** `aic8800/linker.ld` has `.mind_request` without the `PT_NOTE` header that 264-KRN-0358 gave the other programs. I did not check whether anything reads its requests, as `init` starts it.
