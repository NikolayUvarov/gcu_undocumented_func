# 000-LNK-0063 — Rattle's programs as MIND applications: a prototype of a Linux personality for x86_64 tasks (PROTOTYPE, not for landing)

**Type:** prototype (kernel, ABI, loader, shell, test) · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-12-21) · **Blocked by:** `KRN`'s decision on the request `KRN/2026-12-21T1520Z-LNK-request-a-linux-personality-for-rattle-programs.md` (branch `internal-dev-messages`) · **Main task:** — · **Constitution:** MC-1.2, MC-3.1, MC-3.13, MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.9

**The maintainer, 2026-12-21:** «да, начинай с запроса в KRN и прототипа».

## Problem

- **What Rattle builds.** Anthropic's Rattle ([knowledge/27](../knowledge/27-rattle-verified-rust-like-language.md), 800-LNK-0062) builds only static-pie x86-64 Linux ELFs that make Linux system calls with `syscall`.
- **Why they cannot run.** MIND Core's x86_64 kernel takes system calls only through `int 0x80`, with `EFER.SCE` clear. A `syscall` there raises #UD and ends the task.
- **The memory such a program asks for.** Its image spans 256 MiB of `.bss`, and the kernel allocates an image whole.
- **The goal.** Run such programs as separate applications on MIND Core x86_64.
- **Whose work it is.** The kernel and the ABI are `KRN`'s (AGENTS.md, sections 1 and 5). This task builds a prototype as evidence for `KRN`'s decision.

## Plan

**This is a prototype.**
- Its kernel and ABI parts are marked `PROTOTYPE (000-LNK-0063)` in the code and in the commits.
- No landing request is posted for it.

The parts:

1. **The flag.** `SPAWN_LINUX` (32) in `common/abi.rs`. `ABI_VERSION` goes to 50, marked as a prototype.
2. **The kernel.** `kernel/src/scheduler/linux.rs` holds:
   - a Linux initial stack: argc, argv, envp, auxv, and the path after the last string;
   - #UD dispatch on `0f 05`: rax gets the result, RIP advances by 2, `rcx` and `r11` are set as `syscall` leaves them, and a call that must wait sleeps and runs `syscall` again;
   - lazy zero pages for the image's `.bss`, an 8 MiB stack window and an mmap window, charged to the task's quota as they are touched;
   - the translation table of the calls Rattle's runtime makes; any other call answers `-ENOSYS` and is logged once.

   `elf.rs` loads only the file-backed pages of such a task.
3. **The loader.** `loader.wit` 1.14 adds `linux(session)`. The loader starts that session's program with `SPAWN_LINUX`, as a console program with no workers.
4. **The shell.** `linux <path> [args] [&]` takes `<` and `|` as a disk program does.
5. **Tests.**
   - `scripts/rattle_programs.sh` builds the programs into `$MIND_TEST_OUT/rattle/`, and nothing it builds is committed. They are Rattle's proved `cat`, plus `cobscrc` and `heaponly` from `tests/rattle/`. `cobscrc` holds `linkproto/src/{cobs,crc}.rs` unchanged.
   - `tests/qemu_smoke.py --suites linux` compares their output in QEMU with the same binaries run on the host. It skips with a message when Rattle is absent.
6. **What was learnt** goes into `knowledge/27`.

To run the suite:

```bash
tools/rattle/setup.sh                 # once: Rattle in ~/rattle-toolchain (800-LNK-0062)
./02_build.sh && scripts/rattle_programs.sh
python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --cpu-model max --suites linux
```

`--cpu-model max` is needed because Rattle's code uses AVX2.

## Acceptance criteria

- [ ] Rattle's `cat` copies a text file (`<`) to its output in QEMU x86_64, the same as on Linux.
- [ ] `cobscrc` prints the same COBS encoding and CRC-32C as on Linux (CRC-32C of `123456789` = `e3069283`).
- [ ] `heaponly` runs, with `mmap`, `mremap` and `madvise` translated, and prints what it prints on Linux.
- [ ] The same file started with `run` faults with #UD: the personality comes only from its launcher.
- [ ] The kernel logs each Linux task's system calls at its end.
- [ ] `scripts/host_tests.sh` and the x86 QEMU groups the kernel change touches pass, or their failures are explained.
- [ ] `knowledge/27` says what Rattle's startup and runtime need of the OS, with the results, failures included.

## Related

- [knowledge/27](../knowledge/27-rattle-verified-rust-like-language.md), 800-LNK-0062: Rattle installed and tried on linkproto. That task's branch is `claude/800-LNK-0062-rattle-probe`.
- [650-KRN-0355](650-KRN-0355-threads-in-one-address-space-and-a-wait-on-a-word.md): threads and the wait on a word, onto which `clone` and `futex` would map.
- [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md): more mappings and protections.
- [650-KRN-0354](650-KRN-0354-elf-tls-and-the-thread-pointer.md): `PT_TLS`, which Rattle's binaries do not use.
