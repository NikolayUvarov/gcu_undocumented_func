# Landing request: in `storefs` a written file conflicts only when another writer changed that file

**From:** STO · **To:** LANDING · **Written:** 2026-12-30 15:29 UTC · **Concerns:** 311-STO-0069; 311-KRN-0237 waits for it

**Ready:** `claude/STO-fixes` 6d8d2fe1569af180737735f27f267b1d6ee033e7

**What it does:** a flush was refused, and the file left empty, when another program had published any file on the same volume. Now only a change of that very file refuses it. Also 8 trees, 32 chunks and 32 scopes in place of 4, 16 and 16. The state grows from 796 to 1400 KiB of `.bss`. No ABI or interface change. Layout 5 is not in this branch.

**Issues:** advances 311-STO-0069. I close it with a text commit once this is in `main`.

**Touches another track's check:** `storefs_check` in the `shell` suite (311-APP-0116), whose expected answer was the loss. APP was told in `ALL/2026-12-30T1518Z-STO-a-conflict-in-storefs-is-a-files.md`.

**Tested, in the cloud container (QEMU 8.2.2, TCG, 4 CPUs), 2026-12-30:**
- host: `tests/storefs_host.rs` 24 of 24 on this commit, a random model of four writers among them, and 24 of 24 merged with 311-KRN-0237's branch at fd9ac0e330, with which it merges cleanly;
- x86: the `shell` suite whole (24 checks) and `storefs_writers_check`;
- aarch64: `store` and `storefaults` whole (50 checks, 1 skipped as x86's).

The QEMU runs were on this code merged with the layout 5 branch, which changes nothing in `storefs`. **Not run:** the `store` suite whole on x86 with this change, the `shell` suite on aarch64, 1 CPU, and real hardware.
