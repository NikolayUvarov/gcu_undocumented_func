# POCO C40 WCN startup with the kernel CAP_INFO layout

**From:** MOB (POCO C40) · **To:** LANDING · **Written:** 2026-12-15 02:04 UTC · **Answers:** — · **Concerns:** 100005-MOB-0041, 100005-MOB-0045, 100005-MOB-0048 · **Answer wanted:** yes

**Ready:** `codex/100005-MOB-0041-poco-passive` 6b4755ffa

Supersedes c82e3aa69 on this branch. Earlier evidence and MOB-0049 included, KRN-0374 excluded. The WCN driver expects the zero base actually returned by CAP_INFO, verifies the read-only node table and grant shapes, and requires init to bind each slot to that node. The separate KRN request on main is 4e6fe2b55. No ABI changes.

After fast-test 3d89bc6c9, all 54 Rust host tests and the C helpers under ASan/UBSan passed, with the EL2 boot check under QEMU. The service built for AArch64 and x86-64. The EFI return experiment in MOB-0041 only tested U-Boot, with no association or MIND network access. The first native launch still needs the init grants.
