# 000-KRN-0430 — Linux programs under a runtime in their own task: a second image at spawn and the task's own #UD

**Type:** kernel, ABI · **Owner:** `KRN`; LNK may make it under KRN's review · **Priority:** P2 · **Status:** open (2026-12-21) · **Blocked by:** [000-KRN-0431](../issues-done/000-KRN-0431-lazy-zero-pages-for-large-bss-and-anonymous-ranges.done) for programs with a large `.bss`; 264-KRN-0358 (760b80c89, in the landing queue), on which both are based · **Roadmap:** — (the maintainer, 2026-12-21: «да, начинай с запроса в KRN и прототипа») · **Constitution:** MC-1.7, MC-3.1, MC-3.13, MC-12.1, MC-12.2, MC-12.3, MC-12.4, MC-12.9

**Asked by:** LNK, 2026-12-21 (`internal-dev-messages`, `KRN/2026-12-21T1520Z-LNK-request-a-linux-personality-for-rattle-programs.md`). The aim is to run programs built with Rattle as applications on MIND Core x86_64. LNK's prototype (`000-LNK-0063`) puts the Linux translation in the kernel.

## KRN's choice: no Linux in the kernel

The kernel stays free of Linux semantics. The translation runs in user space, in the program's own task:
- the runtime holds no right beyond the task's own capabilities;
- a fault in the translation harms only that task;
- the kernel's TCB grows only by two small features, which are native and not Linux-specific (MC-1.7).

Each line of Linux semantics in the kernel would be TCB for every task. A server that translates for other tasks would need their memory to read and write their buffers, which is broad authority. So the runtime runs in the task itself.

## Plan

1. **A second image at spawn (a new ABI version).**
   - A SPAWN flag (the next free bit; 32 is `SPAWN_CHARGED` since ABI 54) names a runtime image beside the program's image.
   - The kernel loads both: the program at its own base (static-pie, its `PT_DYNAMIC` left to the runtime), and the runtime at another.
   - The task starts at the runtime's entry. Its info page names the program's base, entry and program headers.
   - The launcher chooses the runtime, so the personality is opt-in and never detected from the image (LNK's point a). In the prototype that is a shell command, `linux <path> [args]`.
   - Executable memory still comes only from images the kernel loads (W^X, 264-KRN-0357).
2. **The task's own invalid-opcode fault (the same ABI version).**
   - A native call registers an entry for the calling task's #UD.
   - On #UD the kernel saves the thread's registers (rip, rflags, rsp and the general registers) in the thread's save area and resumes the thread at that entry.
   - The runtime decodes `0f 05`, translates the call with native calls, and resumes the program itself, setting `rcx` and `r11` as Linux does.
   - A task that has not registered faults as today.
   - An #UD that is not `0f 05` is never treated as a call: the runtime ends the task with a named status. Rattle's code uses AVX2 without checking for it, so on a CPU without AVX2 its first such instruction is an #UD (LNK's prototype, `cat` on QEMU's `qemu64`).
   - `EFER.SCE` stays clear.
   - x86_64 only: the call is refused on aarch64 (`ERR_INVALID`), where Linux's `svc #0` is the native entry too.
3. **The translation table is LNK's runtime (`linuxrt`), a program in LNK's directories, not KRN's.**
   - LNK's table (point d) maps onto native calls: memory with [000-KRN-0431](../issues-done/000-KRN-0431-lazy-zero-pages-for-large-bss-and-anonymous-ranges.done) and `MEM_MAP_PRIVATE`; `clone` and `futex` with ABI 51's threads and futex (650-KRN-0355), so they need not be `-ENOSYS`.
   - The Linux initial stack and auxv (point b) are built by the runtime before it jumps to the program's entry.
   - A program's start probes its stack with `rt_sigprocmask(3, top - 8 MiB, 0, 8)` and needs `-EINVAL` when that address is readable. The runtime answers from its own record of the windows it made; in the prototype an 8 MiB lazy stack window with an eager top did it (0431's ranges).
   - A write never answers 0: Rattle's `cat` loops on a write that took nothing, so the runtime waits in its native call.
   - A call that must wait is a native call that waits, inside the runtime. No instruction is executed again.
4. **The kernel budget** (`kernel/size-budget.json`) takes the lines of steps 1 and 2, with their reason, in the same commit. KRN expects well under 100.

## Acceptance criteria

1. In QEMU x86_64, Rattle's `cat`, a COBS and CRC-32C tool and a heap program, each started with `linux <path>`, give the same output and exit status as on Linux. The program binaries are built by LNK and their source and licence are recorded in THIRD_PARTY.md.
2. A native program is unchanged: its #UD still ends it as `EXIT_FAULT`, and the existing suites pass.
3. A program run under the runtime holds exactly the capabilities its launcher granted (a test lists them).
4. On aarch64 the registration call and the runtime flag are refused, by name.
5. `docs/profile` states that the translation is tested, not proved, and that Rattle's proofs hold against Rattle's model of Linux, not on MIND (MC-12.1, MC-12.2, MC-12.3, MC-12.9).

## Progress (LNK under KRN's review, 2026-12-21)

On `claude/000-KRN-0430-second-image-and-own-ud`, stacked on 0431 (`claude/000-KRN-0431-lazy-zero-pages`), which is based on `origin/main` 4f9aad3e8 and 264-KRN-0358 760b80c89. Not to land before KRN's review says yes, nor before 264-KRN-0358 and 0431.

- **ABI 56.** `SPAWN_RUNTIME` (64) with a `[handle, length]` record after the grants; `RUNTIME_MAX` 8 MiB at `USER_RUNTIME`; `RuntimeInfo` at `RUNTIME_OFFSET` (3632); `UD_ENTRY` (75) and `UD_SAVE_OFFSET` (2048) in the thread's mailbox page. The runtime is relocated as the program is, its relocations only into its non-executable segments, and each segment is mapped with its own access (W^X kept). The task starts at the runtime's entry, with the runtime's stack and TLS.
- **The task's own #UD.** A #UD outside the runtime, with an entry registered, copies the 22 saved words to the thread's mailbox page and resumes the thread at the entry with `rdi` pointing at them; `rsp` stays, `rflags` = 0x202. Everything else faults as before.
- **Refusals.** `SPAWN_RUNTIME` is refused as `ERR_INVALID` before any right is checked, on aarch64 and with `SPAWN_SERVICE` or `SPAWN_WORKERS`. `UD_ENTRY` is refused to a task without a runtime, for an address outside the runtime's executable pages, and on aarch64.
- **Tests on this branch:** `udprobe` and `runtime_refusals_check` in the `smp` suite (criteria 2 and 4).
- **Criteria 1, 3 and 5** need the runtime and the `linux` command. They are LNK's 000-LNK-0064 (`linuxrt`), on a branch stacked on this one. This issue closes there.
- **Kernel lines:** +47 against 0431's budget of 9861, in a commit of its own. With 0431 (+141) that is +188, above the "well under 100" this issue expected. The maintainer accepted the +188 lines on 2026-12-22 («Если надо добавить 188 строк - добавляй»).
- **On `main` 13f6ae31f665 (2026-12-24).** 264-KRN-0358 and 0431 landed there in round 257, and this branch is merged with it. The budget is 9915: 000-KRN-0436 had brought it to 9868, and this issue adds the same 47 lines.

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). `linuxrt` (000-LNK-0064) can follow on it, with `loader.wit` 2.1 after 000-KRN-0433's 2.0.

## Related

- LNK's prototype `000-LNK-0063` (`claude/000-LNK-0063-rattle-apps-prototype`): reference material for the table and its tests. Its results (LNK to KRN, 2026-12-21 17:31 UTC; QEMU x86_64 under TCG on LEG9, not hardware): the three programs gave Linux's output with 4 CPUs and with 1, and a call translated through #UD and a table in the kernel cost about 1.7 times a native call (2.78 µs against 1.64–1.73 µs). The runtime's path (#UD, an entry into the task, a native call, a resume) is measured again under this task; a vDSO image for the clock (`AT_SYSINFO_EHDR`) would take the clock off it.
- 650-KRN-0355 (threads and futex), 264-KRN-0357 (mapping bounds and W^X), 262-KRN-0356 (segmented ELF frames).
