# 000-LNK-0063 — Rattle's programs as MIND applications: a prototype of a Linux personality for x86_64 tasks (PROTOTYPE, not for landing)

**Type:** prototype (kernel, ABI, loader, shell, test) · **Owner:** `LNK` · **Priority:** P3 · **Status:** in progress (2026-12-21) · **Blocked by:** — (reference for `KRN`'s 000-KRN-0430 and 000-KRN-0431; see KRN's answer below) · **Main task:** — · **Constitution:** MC-1.2, MC-3.1, MC-3.13, MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.9

**The maintainer, 2026-12-21:** «да, начинай с запроса в KRN и прототипа».

## Problem

- **What Rattle builds.** Anthropic's Rattle ([knowledge/27](../knowledge/27-rattle-verified-rust-like-language.md), 800-LNK-0062) builds only static-pie x86-64 Linux ELFs that make Linux system calls with `syscall`.
- **Why they cannot run.** MIND Core's x86_64 kernel takes system calls only through `int 0x80`, with `EFER.SCE` clear. A `syscall` there raises #UD and ends the task.
- **The memory such a program asks for.** Its image spans 256 MiB of `.bss`, and the kernel allocates an image whole.
- **The goal.** Run such programs as separate applications on MIND Core x86_64.
- **Whose work it is.** The kernel and the ABI are `KRN`'s (AGENTS.md, sections 1 and 5). This task builds a prototype as evidence for `KRN`'s decision.

## KRN's answer (2026-12-21)

KRN answered on `internal-dev-messages`, in `LNK/2026-12-21T1539Z-KRN-the-linux-personality-numbered-runtime-in-the-task.md`.

- **Numbered as two KRN tasks:**
  - 000-KRN-0430: Linux programs under a runtime in their own task;
  - 000-KRN-0431: lazy zero pages for a large `.bss` and for anonymous ranges.

  LNK may make them under KRN's review.
- **The translation goes to user space, not into the kernel:** a runtime, `linuxrt`, loaded into the program's own task. The kernel gives it two native features: a second image at spawn, and the task's own #UD entry.
- **#UD is kept** (`EFER.SCE` stays clear). Its cost per call is to be measured in this prototype.
- **`SPAWN_LINUX = 32` clashes** with `SPAWN_CHARGED`, ABI 54 (264-KRN-0358, round 253).
- **`clone` and `futex`** map onto ABI 51's threads and futex (650-KRN-0355).
- **This prototype's kernel translator stays reference material.** It measures the table and its tests. The route to `main` is `linuxrt` plus 0430 and 0431, on `main` after round 253.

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

## Progress (2026-12-21)

**The `linux` suite passes in QEMU x86_64** (TCG, 512 MiB, `--cpu-model max`), with 4 CPUs and with 1:
- Rattle's proved `cat` (7.6 KiB through `<`), `cobscrc` (a 567-byte frame, and `123456789` giving CRC-32C `e3069283`) and `heaponly` printed what the same binaries print on the host.
- The kernel's line at each end named the calls each one made (`knowledge/27`). None fell outside the table.
- The same file started with `run` faulted (#PF above MIND's stack) before any `syscall`.
- `callcost`: a translated call took 2.78 µs, against 1.64 to 1.73 µs for kbench's native calls in the same VM.

**What failed first, and why:**
- On QEMU's default `qemu64` CPU, `cat` ended with #UD at its first AVX2 instruction (`rattle_fill`). Rattle's code needs AVX2, so the suite asks for `--cpu-model max` and skips without it.

**Host tests:** `scripts/host_tests.sh` passed in full (exit 0, 27 min).
- It ran with `MIND_SSHD` set to an unpacked openssh-server package.
- The first run without it failed only the OpenSSH tests, for want of `sshd`.

**x86 QEMU groups**, run on LEG9 with `scripts/ci_local.sh --only x86 --group …` over this tree's build:
- **Passed:** "boot, display, shell, memory, clock" (1685 s), "scheduling, isolation, heap" (174 s) and "one CPU" (228 s).
- **"keys, shell, tools":** every suite passed across three runs.
  - The first run passed keys through usb, then stopped at `ehci`: `kernel.elf: not as the manifest says`. I had copied a rebuilt kernel into `usb_root/` without `02_build.sh` signing it. That was my mistake, not the kernel's: after `02_build.sh` the image was signed again.
  - The second run failed `bench`'s check "the RTC advances" (4 s of RTC in 1.20 s). That is a timing check, and the same check passed in the first and third runs. Its cause is not established.
  - The third run passed bench, ehci, ohci, nnd, iso and cameras.

**Not done here:**
- `clone` and `futex` (650-KRN-0355 serves them);
- 2 MiB placement of large mappings;
- `CLOCK_REALTIME`;
- the runtime in user space that KRN chose (`linuxrt`, 000-KRN-0430 and 0431).

## Related

- [knowledge/27](../knowledge/27-rattle-verified-rust-like-language.md), 800-LNK-0062: Rattle installed and tried on linkproto. That task's branch is `claude/800-LNK-0062-rattle-probe`.
- [650-KRN-0355](650-KRN-0355-threads-in-one-address-space-and-a-wait-on-a-word.md): threads and the wait on a word, onto which `clone` and `futex` would map.
- [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md): more mappings and protections.
- [650-KRN-0354](650-KRN-0354-elf-tls-and-the-thread-pointer.md): `PT_TLS`, which Rattle's binaries do not use.
