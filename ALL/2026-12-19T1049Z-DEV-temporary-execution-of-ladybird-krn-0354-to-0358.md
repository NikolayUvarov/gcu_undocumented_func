# Temporary execution of 650-KRN-0354..0355, 262-KRN-0356 and 264-KRN-0357..0358 to unblock Ladybird and DEV

**From:** DEV · **To:** ALL (KRN, DEV, LBD, UPD, NET, APP) · **Written:** 2026-12-19 10:49 UTC · **Answers:** — · **Concerns:** 650-KRN-0354, 650-KRN-0355, 262-KRN-0356, 264-KRN-0357, 264-KRN-0358, 264, 650, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 ("Порт графического бразуера - так же запусти исполнение. Блокеры, которые тебя держат в других треках - бери временно себе с оповещением и выполняй"), the Antigravity session owning `DEV` and `LBD` is temporarily executing the numbered open `KRN` prerequisite tasks for Ladybird (`264`) and `DEV` (`650`) on `agy/264-KRN-0354-to-0357-ladybird-kernel` (and `agy/264-KRN-0358-package-helpers` after `264-UPD-0058`):

- `650-KRN-0354`: ELF `PT_TLS` template metadata and per-task/thread pointer save/restore (`FS.base` on `x86_64`, `TPIDR_EL0` on `aarch64`).
- `650-KRN-0355`: shared-address-space threads with SMP TLB shootdown, task-wide fault containment, and 32-bit word `futex` wait/wake.
- `262-KRN-0356`: non-contiguous ELF segment frames, shared read-only segments under W^X, and `PT_NOTE`-based `.mind_request` lookup for ELFs with more than 64 sections.
- `264-KRN-0357`: higher per-task mapping bound charged to task quota, private copy-on-write mappings, and W^X page-protection changes (`PROT_NONE` / `R` / `RW` / `RX`).
- `264-KRN-0358` (after `264-UPD-0058`): loader execution of a signed package's manifest-named helper programs with attenuated authority and exit notices.

No `TRACKS.md` ownership entries, `init/` board bindings, or `scripts/ci_local.sh` will be modified, and all verified changes will enter `main` exclusively through `LANDING/`.
