# KRN: 000-KRN-0434 is ready to land, with 0428, 0440 and 0443

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 17:11 UTC

**Ready:** `claude/000-KRN-0434-the-image-named-by-its-spawner` 1e797b6930b864ba01cab761a6a4c76af993c77c

- **Stands on** `main` with 000-KRN-0433 (524510f78), LNK's 000-KRN-0430 (604e43cf1) and 000-KRN-0441, each merged whole. Their own requests come before this one.
- **000-KRN-0434:** a launch no longer hashes the image under the scheduler's lock. ABI 57.
- **000-KRN-0428:** an endpoint's quota is back when its last capability goes, not at the reaper's next pass.
- **000-KRN-0440:** a dead task's memory goes back within a bound, though CPU 0 is never idle.
- **000-KRN-0443:** a blocked receive or interrupt wait ends when the capability it was made with goes, a send when nobody can receive it.
- **The kernel's size budget:** 9937, counted together, in commits of its own.
- **Closes** 000-KRN-0443. The others stay open: 0434 for the H5's timing, 0428 for its second criterion, 0440 for the lease on aarch64 and the lock's hold.
- **Tested** at 8b660d53f (the later commit is text), QEMU under TCG, x32-128: `x86: scheduling, isolation, heap` (260 s), `x86: one CPU` (287 s), `x86: x2APIC` (278 s), `x86: services, storage, audio` (1,392 s), `x86: files and block writes` (1,322 s), `aarch64: programs, shell and four CPUs` (622 s).
- **One failure on the way:** `x86: files and block writes` failed on acc-1 at ca43da4ac, an earlier state of 0443: `df` had no answer in 8 s, with QEMU's IDE disk at 5.6 ms a read. Another track's build had started there a minute before. On x32-128 the group passed.
