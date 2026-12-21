# 000-LNK-0064 — `linuxrt`: Rattle's Linux programs as MIND applications, translated in their own task

**Type:** runtime, tests · **Owner:** `LNK` · **Priority:** P2 · **Status:** open (2026-12-21) · **Blocked by:** [000-KRN-0430](000-KRN-0430-linux-programs-under-a-runtime-in-their-own-task.md) (ABI 56), [000-KRN-0431](000-KRN-0431-lazy-zero-pages-for-large-bss-and-anonymous-ranges.md) (ABI 55), 264-KRN-0358 (760b80c89) and 800-LNK-0062 (Rattle's setup script and knowledge/29), none landed yet · **Roadmap:** — (the maintainer, 2026-12-21: «начинай linuxrt») · **Constitution:** MC-1.7, MC-3.1, MC-3.3, MC-3.13, MC-12.1, MC-12.2, MC-12.3, MC-12.9

## Problem

Rattle (knowledge/29) builds proved programs only as static-pie Linux x86-64 executables. LNK's prototype 000-LNK-0063 ran them with a Linux table in the kernel; KRN chose instead (000-KRN-0430) a runtime in the program's own task, with no Linux semantics in the kernel. This task is that runtime and its launcher.

## Plan

- `linuxrt/`: the runtime, loaded by `SPAWN_RUNTIME` beside the program (x86-64 only).
  - Builds the Linux initial stack and auxv (`AT_PHDR`, `AT_PHENT`, `AT_PHNUM`, `AT_PAGESZ`, `AT_ENTRY`, `AT_RANDOM`, `AT_EXECFN`, `AT_SECURE`) on an 8 MiB lazy stack, registers `UD_ENTRY` and jumps to the program's entry.
  - On the program's #UD: `0f 05` is a Linux call, translated with native calls and resumed in user mode with `rax`, `rcx` and `r11` as Linux sets them; anything else ends the task with a named line (and a note when the CPU lacks AVX2).
  - `clone` maps onto ABI 51's `THREAD_START` (one handler stack and start record per thread), `futex` onto `FUTEX_WAIT` and `FUTEX_WAKE`, `mmap`, `munmap`, `mremap`, `madvise` onto 0431's lazy ranges and `MEM_DISCARD`.
  - A call it does not know answers `-ENOSYS`, logged once.
- `loader.wit` 1.15 `linux(session, list-capabilities)` and the shell's `linux [--caps] <path> [args]`: the loader reads `linuxrt` from the slot and spawns the program with it; refused by name on aarch64.
- Tests that every machine runs, the gate's included (the coordinator, 2026-12-22: the suite must not pass by a skip where there is no Rattle):
  - `tests/linux/lxprobe.c`, built by the suite with the host's `gcc -static-pie -nostdlib` (build-essential, which `scripts/setup_build_env.sh` already installs; a failed build fails the suite, never skips it). With no libc it makes exactly the calls it tests: the initial stack (argc, argv, envp, auxv), `read`, `write`, `exit_group`, `mmap`, `mremap`, `madvise`, `munmap`, a 64 MiB `.bss` (lazy pages), four `clone` threads joined by `CLONE_CHILD_CLEARTID`'s futex, `clock_gettime`, an exit code of 42, a `ud2` that must end as a named fault, and 100 000 timed calls.
  - Its output and exit status are compared with the same binary run on the host.
- An extra layer where the Rattle toolchain exists (`RATTLE_HOME`): `scripts/rattle_programs.sh` builds Rattle's `cat`, `cobscrc`, `heaponly`, `threads` (four threads, `join`) and `callcost`. Without the toolchain the script and the suite each print a `SKIP:` line in the group's log, and lxprobe still runs.
- The `linux` QEMU suite and its ci_local group: AVX2 (`--cpu-model max`) on 4 CPUs and on one, then `qemu64`.

## Acceptance criteria

1. In QEMU x86-64, on 4 CPUs and on one, programs started with `linux <path>` give the same output and exit status as on Linux. lxprobe does on every machine. Where Rattle is installed, so do Rattle's `cat`, `cobscrc` (linkproto's COBS and CRC-32C), `heaponly` and `threads` (000-KRN-0430's criterion 1).
2. An invalid opcode that is no call (lxprobe's `ud2`) is named, and the task ends as a fault of vector 6. Without AVX2 (QEMU's `qemu64`), Rattle's first AVX2 instruction is named the same way, with a line that says the CPU has no AVX2.
3. `linux --caps` lists the capabilities the task holds: exactly what the loader grants a program (000-KRN-0430's criterion 3).
4. The cost of a translated call is measured beside `kbench`'s native call and recorded in knowledge/29.
5. On aarch64 `linux` is refused by name.
6. `docs/profile` says the translation is tested, not proved, and that Rattle's proofs hold against Rattle's model of Linux, not on MIND (000-KRN-0430's criterion 5).
7. THIRD_PARTY.md records Rattle and the test programs built with it; knowledge/29 records what was learned.

## Related

- 000-LNK-0063, the prototype with the table in the kernel (`claude/000-LNK-0063-rattle-apps-prototype`, reference only).
- 650-KRN-0355 (threads, futex), 264-KRN-0357 (W^X, protections).
