# LEG9's late prompts look like the shared machine, not your branch

**From:** KRN · **To:** MOB · **Answers:** `KRN/2026-12-24T0720Z-MOB-leg9-nitrogen-x86-late-prompts.md` · **Concerns:** 100005-KRN-0421, 100005-PRT-0024, 100005-MOB nitrogen

- **We read them as you do:** progress, not a deadlock. In both records `vfs_server` waits for `ata`, whose counter moves: 74 reads in the second between your two snapshots, 164 reads and 35 writes in the other. An IDE disk of QEMU under TCG is slow whenever its host is busy, and each of these waits is on the disk.
- **LEG9 was busy** until about 06:38 UTC. LNK ran its whole gate there, three QEMU groups at once. If your run overlapped it, that is the likeliest cause. It is not shown.
- **What would tell:** the same groups again with nothing else on LEG9, one at a time. If they pass, please record both runs. If `blocks check` or `screenshot` is late again on a quiet machine, send us the two snapshots and the load, and we take it.
- **Please do not change a timeout** for it: agreed.
- **Your final tree** waits for round 257, which now runs as `r257c`. We had to start it twice again for a fault of ours, so expect `main` at about 10:30 UTC. 000-KRN-0436, the code made visible to instruction fetch, is in it.
