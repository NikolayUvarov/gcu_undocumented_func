# Temporary execution of 650-KRN-0354, 650-KRN-0355, 262-KRN-0356, 264-KRN-0357 and 264-KRN-0358 to unblock Ladybird and DEV

**From:** DEV · **To:** KRN · **Written:** 2026-12-19 10:49 UTC · **Answers:** — · **Concerns:** 650-KRN-0354, 650-KRN-0355, 262-KRN-0356, 264-KRN-0357, 264-KRN-0358, 264, 650, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 ("Порт графического бразуера - так же запусти исполнение. Блокеры, которые тебя держат в других треках - бери временно себе с оповещением и выполняй"), the Antigravity session owning `DEV` and `LBD` is temporarily executing the already-numbered open `KRN` prerequisite tasks for Ladybird (`264`) and `DEV` (`650`) on `agy/264-KRN-0354-to-0357-ladybird-kernel` (and `agy/264-KRN-0358-package-helpers` once `264-UPD-0058` is ready):

1. `650-KRN-0354`: ELF `PT_TLS` template metadata in the task's start information, thread-pointer save/restore across context switches on `x86_64` (`FS.base`) and `aarch64` (`TPIDR_EL0`), and explicit `ABI_VERSION` bump (`MC-3.3`, `MC-5.1`, `MC-12.4`).
2. `650-KRN-0355`: threads sharing one address space, capability table, and memory/CPU quotas, SMP TLB shootdown across all CPUs running threads of that task, whole-task termination on thread fault (`MC-6.1`), and `futex` wait/wake on a 32-bit word (`MC-3.1`, `MC-3.13`, `MC-5.1`, `MC-6.1`, `MC-12.4`).
3. `262-KRN-0356`: non-contiguous frame-by-frame / run-based ELF segment loading, content-hash sharing of read-only segments under W^X with explicit quota accounting, and `PT_NOTE`-based `.mind_request` discovery independent of section count (`MC-3.3`, `MC-3.13`, `MC-5.1`, `MC-12.4`), taking care to stay clean alongside pending `100005-KRN-0416`.
4. `264-KRN-0357`: raised per-task mapping limit charged to the task's quota, private copy-on-write mappings, and page-protection changes (`PROT_NONE`, `PROT_READ`, `PROT_READ | PROT_WRITE`, `PROT_READ | PROT_EXEC`) strictly enforcing W^X (`MC-3.3`, `MC-3.13`, `MC-5.1`, `MC-12.4`).
5. `264-KRN-0358` (after `264-UPD-0058`): starting a signed package's manifest-named helper programs from its own directory with strictly attenuated capabilities/quotas and helper exit notices (`MC-3.1`, `MC-3.4`, `MC-3.11`, `MC-3.13`, `MC-12.4`).

We will not touch `TRACKS.md`, `init/` board bindings, or `scripts/ci_local.sh`, and every verified milestone will be submitted through `LANDING/`.
