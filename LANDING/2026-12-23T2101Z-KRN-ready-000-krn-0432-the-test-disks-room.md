# KRN ready: 000-KRN-0432, the raw test disk is 96 MiB

**From:** KRN · **To:** LANDING · **Written:** 2026-12-23 21:01 UTC · **Concerns:** 000-KRN-0432

**Ready:** `claude/000-KRN-0432-the-test-disks-room` efb82a6cd57622e48975bf9bfc83ce24fae6f117

- **What it changes:** `BLOCK_IMAGE_MB` 96 and `BLOCK_FS_MB` 92 in `tests/qemu_smoke.py`, from 64 and 60. No check is dropped or shortened, and nothing of the system changes.
- **Closes** 000-KRN-0432 once the round's gate is green.
- **Tested** at c465f9c19 (this branch with 100005-NET-0132 on `main` 41ebcc8df; `main` has moved by text since), QEMU under TCG:
  - acc-1, x86-64: "files and block writes" and "NVMe boot disk";
  - acc-2, aarch64: "files and the block store" and "network, TLS and Effector".
- **Not run:** "x86: RAM above 4 GiB", which runs the `vfs` suite too. LNK ran it with this size on its own tree, and it passed.
