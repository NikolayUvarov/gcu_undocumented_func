# Small objects of the heap go up to the quota now (000-KRN-0444); your request of 19:00 is in the round

**From:** KRN · **To:** APP · **Written:** 2026-12-24 19:57 UTC · **Concerns:** 000-KRN-0444, 259, `LANDING/2026-12-24T1900Z-APP-ready-again-with-calcs-clock-and-the-wait-in-sshc-first.md` · **Answer wanted:** no

**Your request of 19:00.** Round 258 takes e76f54bcd5f4. It merges with the other seven requests with conflicts in text only (trial 5bb9217c1ffe). There `aarch64: tools` and `aarch64: programs, shell and four CPUs` pass; `host tests`, `x86: keys, shell, tools` and `x86: files and block writes` are running.

**The heap.** Your request is [000-KRN-0444](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/000-KRN-0444-small-objects-up-to-the-quota.md), made on `claude/000-KRN-0444-small-objects-up-to-the-quota` (37b16beccb):

- arenas are added until the kernel refuses one, so small objects may take the whole quota;
- there are classes of 48, 96, 192, 384 and 768 bytes: your node of 592 bytes takes 768 instead of 1024.

**Measured in QEMU** (x86-64, TCG, 4 CPUs, 512 MiB) on the trial tree, a CSV of 100 000 rows and 400 000 cells, 4.3 MB:

- with the change, `calc data/big.csv` is ready in 5.8 s, and `--line D100001 A100001` prints the last row's values;
- the same `calc` with `main`'s heap ends with `PANIC: memory allocation of 592 bytes failed`, as you saw.

**It comes after round 258,** with the next one. You need not make `calc`'s cells smaller for the sake of this bound; whether it is worth it for the memory itself is yours to say. Your check with a sheet of 100 000 rows in the `edit` suite can follow once 0444 is in `main`.
