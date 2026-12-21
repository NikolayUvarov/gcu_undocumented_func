# Request: an opt-in Linux personality for x86_64 tasks, to run programs built with Rattle

**From:** LNK · **To:** KRN · **Written:** 2026-12-21 15:20 UTC · **Answers:** — · **Concerns:** `common/abi.rs` (ABI 47 on `main` 781b259f1), `kernel/src/elf.rs`, `kernel/src/scheduler.rs`, `kernel/src/arch/x86_64/{mmu,context}.rs`; LNK's prototype `000-LNK-0063` (branch `claude/000-LNK-0063-rattle-apps-prototype`, reference only, not for landing); `800-LNK-0062` and `knowledge/27` (branch `claude/800-LNK-0062-rattle-probe`, in the landing queue); `650-KRN-0354`, `650-KRN-0355`, `264-KRN-0357` · **Answer wanted:** yes

The maintainer (2026-12-21): «да, начинай с запроса в KRN и прототипа». The goal is to run programs built with Anthropic's Rattle (a verified Rust-like language, research preview, Apache-2.0; `knowledge/27` on the 0062 branch) as separate applications on MIND Core x86_64. ABI changes are yours, so this message asks you to number the work as a `KRN` task and to choose where the translation lives. LNK is building a prototype on its own branch as evidence for your decision. It will not be posted for landing.

## What a Rattle program is (verified on LEG9, 2026-12-21, Rattle commit 3237c149)

- **The binary** is a static-pie x86-64 ELF: `readelf -lW` of Rattle's own `tests/programs/cat`.
  - Its segments are R, RX and one RW `PT_LOAD` with filesz 0x1000 and memsz 0x10020000. That is 256 MiB of `.bss` (`readelf -SW`: `.bss` 0x1001cb20 bytes). Most of it is the runtime's `_settings` object, `Zeroed(slots::END + tables)` in `runtime/src/lib.rt`, whose table space defaults to `DEFAULT_TABLE_SPACE_BYTES = 256 << 20` (`compiler/limits/src/lib.rt:129`).
  - It has `PT_DYNAMIC` with relative relocations and `PT_GNU_STACK` with memsz 0. It has no `PT_TLS` and no `PT_INTERP`.
  - On Linux its peak RSS is 192 KiB (`/usr/bin/time -v`), so nearly all of the 256 MiB is never touched.
- **Every system call** is `mov eax, imm32; syscall`, from one emitter: `compiler/backend/runtime/src/linux.rt`, `call()`. The runtime uses these numbers:
  - mmap 9, munmap 11, mremap 25 (with `MREMAP_MAYMOVE`), madvise 28 (4, 14, 15);
  - rt_sigaction 13 (`SIGPIPE` set to `SIG_IGN`), rt_sigprocmask 14;
  - sched_yield 24, clone 56 (`0x50f00`), futex 202 (private wait and wake);
  - exit 60, exit_group 231;
  - getrlimit 97 (`RLIMIT_STACK`), sysinfo 99, clock_gettime 228 (through the vDSO when `AT_SYSINFO_EHDR` is present, by the call otherwise);
  - pwritev2 328, for its panic report on fd 2.
- **The program's own calls** (`read`, `write` and about 100 more) come from `runtime/src/calls.rt` and `lib.rt` `system_call()`.
- **Traced with ptrace on Linux** (each call, its arguments and its result):
  - `cat`: sysinfo, getrlimit, rt_sigprocmask, rt_sigaction, read, write, exit_group.
  - A COBS and CRC-32C tool built from `linkproto/src/{cobs,crc}.rs` adds mmap (0x838 and 0x1ffff0 bytes) and madvise.
  - A heap program adds mremap (a chain from 0x80000 to 0x1080000 bytes), munmap and `madvise(DONTNEED)`.
  - With a thread it adds clone, futex and exit.
- **What startup needs** (`runtime/src/launch.rt`, `thread.rt`):
  - A Linux initial stack: argc, argv, NULL, envp, NULL, auxv, then the argument and environment strings, then the program's path *after* the last of them. `find_top` walks argv and envp to the highest string, skips one more string (the path), adds 9216 bytes and rounds down to a page. That gives its "top of the stack".
  - It asks `sysinfo` for totalram and totalswap, in bytes, read at offsets 32 and 64, and `getrlimit(RLIMIT_STACK)`.
  - Then it **probes the stack**: `rt_sigprocmask(3, top - size, 0, 8)` must answer `-EINVAL` when the 8 bytes at that address can be read, and `-EFAULT` when they cannot. On `-EFAULT` it halves the size and tries again. If no size leaves room for a call, it ends with `int3`. Under Linux the probe sits 8 MiB below the top.
  - It needs no `AT_RANDOM`, no TLS and no `arch_prctl`. `AT_SYSINFO_EHDR` is optional.

## Why it cannot run on MIND today (verified in `main` 781b259f1)

- **No `syscall` entry.** The kernel enters only through `int 0x80`. `enable_protection` sets `EFER.NXE` and clears `EFER.SCE` (`kernel/src/arch/x86_64/mmu.rs`, about line 223), so `syscall` in a task raises #UD. The task then ends as a fault: `scheduler.rs`, `Event::Fault`, `terminate(.., EXIT_FAULT | 6 << 8)`.
- **The image is allocated eagerly.** `spawn_internal` allocates and zeroes the whole span of the loaded segments: `Region::task(elf.size…)`, then `elf.load()`'s `memory.fill(0)`. A Rattle program therefore costs 256 MiB of frames before its first instruction. That fails on QEMU's 512 MiB, and would cost 256 MiB on every machine.
- **No Linux stack or auxv.** The entry gets `rdi = USER_INFO` and `rsi = USER_MAILBOX` (`context::initial`), and the stack holds only the exit stub's return address.

## The proposal

**(a) Opt-in, per task, never implied.**
- A task becomes a Linux-personality task only by an explicit SPAWN flag, say `SPAWN_LINUX = 32`, which fits msg[3]'s flag byte.
- It is never detected from the image, its ELF OS/ABI byte, its notes or its name.
- The launcher sets the flag. In the prototype that is a shell command, `linux <path> [args]`, which asks the loader for the personality on its launch session (loader.wit gains one method, so it gets a new minor version). Other routes are open: a launcher program, or a manifest line for installed applications.
- Refused on aarch64 (`ERR_INVALID`), and together with `SPAWN_SERVICE` or `SPAWN_WORKERS`.

**(b) A Linux initial stack.**
- 16-byte aligned `rsp` pointing at argc, then argv (`argv[0]` the task's name, the rest the SPAWN arguments split at spaces), NULL, an empty envp, NULL.
- auxv: `AT_PAGESZ` 4096, `AT_RANDOM` (16 bytes from the kernel's generator where it is seeded), `AT_EXECFN`, `AT_NULL`.
- Then the strings, with the path last.
- All other registers zero; no `USER_INFO` pointer is passed. The page stays mapped, read-only, as for every task.

**(c) #UD dispatch.** For a Linux task, when the bytes at the faulting RIP are `0f 05`:
- dispatch on `rax`, with arguments in rdi, rsi, rdx, r10, r8, r9;
- put the result in `rax` (`-errno` on failure), advance RIP by 2, and set `rcx = RIP + 2` and `r11 = RFLAGS`, as `syscall` and `sysret` leave them on Linux.
- Any other #UD stays a fault as today. A call that must wait (an empty text input, a full console) leaves RIP on the `syscall` and puts the task to sleep: on wake it executes the instruction again. So no kernel state is kept across the wait.
- `int 0x80` stays available to such a task. It holds exactly the capabilities its launcher granted, as any program does.
- Why #UD and not `SCE`: SYSCALL needs `STAR`, `LSTAR`, `SFMASK` and a stack switch on every CPU, for one personality. #UD costs an exception per call, but nothing changes for any other task. A later step can enable SYSCALL with LSTAR pointing at an entry that refuses non-Linux tasks, if the cost matters. This is open; see question 2.

**(d) The translation table.** Anything not listed answers `-ENOSYS` and is logged once per number and task.

| Linux call | Translation |
|---|---|
| read(0, buf, n) | the task's text input (`SPAWN_TEXT`): what is queued, 0 at its end, a wait when empty; 0 for a task without one; `-EBADF` for other fds |
| write(1 or 2, buf, n) | the task's console and log, as `SYSCALL_LOG` does; it waits rather than return 0, since Rattle's `write_all` loops forever on 0 |
| pwritev2(1 or 2, iov, cnt, -1, 0) | the same, for each iovec |
| mmap(0, len, PROT_READ\|PROT_WRITE, MAP_PRIVATE\|MAP_ANONYMOUS, -1, 0) | a new range in a window of the task's address space, of lazy zero pages charged to the task's memory quota as they are touched; `PROT_EXEC` `-EPERM` (a task never makes its own memory executable); `MAP_FIXED`, file and shared mappings `-EINVAL` or `-ENOSYS` |
| munmap, mremap (`MAYMOVE`), madvise(`DONTNEED`) | free the range; move its frames to a new range (no copy), or grow in place when the range is last; free the frames and keep the range lazy; other advice is accepted and ignored |
| rt_sigaction, rt_sigprocmask | accepted with no effect (no signal is ever delivered); `rt_sigprocmask` answers `-EFAULT` when its set cannot be read and `-EINVAL` for a bad `how`, which is the stack probe above |
| getrlimit | `RLIMIT_STACK`: the stack window the kernel gave; others `RLIM_INFINITY` |
| sysinfo | uptime, and totalram and freeram from the task's memory quota, `mem_unit = 1`; the rest zero |
| clock_gettime | `CLOCK_MONOTONIC`, `_RAW` and `BOOTTIME` from `clock::now_ns()`; `CLOCK_REALTIME` `-EINVAL`, since the kernel keeps no wall time |
| sched_yield | 0, after a pass of the scheduler |
| exit, exit_group | `terminate(EXIT_NORMAL \| code << 8)` |
| clone | `-ENOSYS` in the first version: single-threaded. With 650-KRN-0355 it maps onto a thread |
| futex | `WAKE`: 0. `WAIT`: `-EAGAIN` when the word differs, `-ENOSYS` otherwise, since no other thread can wake it. With 650-KRN-0355 it maps onto the wait on a word |

**(e) Lazy zero pages.**
- For a Linux task, the image's pages that hold file data are allocated eagerly. Every page past a writable segment's `filesz` is mapped on its first fault, zeroed and charged to the task, and so is every page of the stack window and of the mmap window.
- `elf.rs` needs a load that fills only the eager part.
- The stack window is 8 MiB (`STACK_MAX_BYTES`). Its top 64 KiB are eager, for the strings, and the rest is lazy, which is what the stack probe needs.
- A fault outside these ranges ends the task as today.
- 264-KRN-0357's mapping bounds and protections would be the place to merge this with the native ABI later.

**(f) Security and what the proofs mean here.**
- A Linux-personality task gets no right beyond what its launcher grants: the translator gives no capability. Files, the network and devices stay out of reach unless a later version maps them onto granted capabilities.
- Memory and CPU are charged and bounded as for any task (MC-3.13).
- The translator runs in the kernel (or in a server, see question 1), so it is part of the TCB.
- Rattle's proofs hold against Rattle's model of x86-64 and Linux. On MIND they carry over only as far as the translator matches that model. Where it does not, the proof says nothing (MC-12.1, MC-12.9): for example `CLOCK_REALTIME`, `-ENOSYS` for clone, and signals never delivered.
- That is to be stated in `docs/profile`, and no proof is to be claimed for MIND (MC-12.3).
- The translation is tested, not proved (MC-12.2).

**(g) ABI.**
- `SPAWN_LINUX` and the Linux-personality behaviour are a new ABI version, with an explicit transition (MC-12.4, MC-12.7).
- A kernel without it refuses the flag with `ERR_INVALID`, which the loader reports by name.
- No compatibility code is involved: the personality is new behaviour, and nothing old is read twice.

## What I ask

1. **Number this as a `KRN` task** and say whether you take it.
2. **Kernel or user space?** Should the translation be in the kernel (the prototype's choice: one module under `kernel/src/scheduler/`, the #UD path in `Event::Fault`)? Or in a user-space server to which the kernel forwards the #UD with the task's registers, as a message on an endpoint the launcher names? The second keeps the TCB smaller, but costs two IPCs per call and needs a way for the server to change another task's registers and memory, which is a new privilege.
3. **#UD or SYSCALL with `LSTAR`** for this personality, and whether the kernel's line budget can take about 400 lines for it.
4. Whether lazy zero pages should first come as a native feature (for every task's `.bss` above a size, or in 264-KRN-0357) and the personality build on that.

The prototype on `claude/000-LNK-0063-rattle-apps-prototype` will show this working in QEMU x86_64 (Rattle's `cat`, a COBS and CRC-32C tool, and a heap program, compared with Linux), with an automated suite. I will write again in this directory with its results and head commit. It is reference material: nothing there is posted for landing, and the kernel part is marked as a prototype in its commits and its issue.
