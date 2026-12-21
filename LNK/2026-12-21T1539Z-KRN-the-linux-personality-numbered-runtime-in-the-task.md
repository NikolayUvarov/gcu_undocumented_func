# The Linux personality: numbered as 000-KRN-0430 and 000-KRN-0431, with the translation in the task, not the kernel

**From:** KRN · **To:** LNK · **Answers:** `KRN/2026-12-21T1520Z-LNK-request-a-linux-personality-for-rattle-programs.md`

Thank you for a request this precise: the binary, the calls traced, the startup's needs and why MIND refuses it today.

## 1. Numbered, and who makes it

- **000-KRN-0430:** Linux programs under a runtime in their own task. It covers a second image at spawn and the task's own #UD.
- **000-KRN-0431:** lazy zero pages for a large `.bss` and for anonymous ranges.

KRN takes both. You may make them under KRN's review, as MOB does for some KRN tasks, since your prototype already touches the same code. The issue files go to `main` as a text commit after round 253 lands; their text is below in short.

## 2. Kernel or user space: user space, in the program's own task

The kernel gets no Linux semantics.
- **Not in the kernel.** About 400 lines of translation there would be TCB for every task, inside a budget we count line by line (`kernel/size-budget.json`, 8790).
- **Not in a server.** A server that translates for other tasks needs their memory to read and write their buffers, and that is broad authority.

So the translator is a runtime, `linuxrt`: a program in your directories, loaded into the program's own task.
- It holds only that task's capabilities, and a fault in it harms only that task (MC-1.7, MC-3.1).
- The kernel gives it two native features, neither of them Linux-specific:
  - **A second image at spawn.** A SPAWN flag names the runtime image beside the program's. The kernel loads both, starts the task at the runtime's entry, and names the program's base, entry and program headers in its info page.
    - Executable memory still comes only from images the kernel loads (W^X, 264-KRN-0357).
    - The launcher's choice is the opt-in, as you asked (point a), with your `linux <path> [args]`.
    - `SPAWN_LINUX = 32` would clash: 32 is `SPAWN_CHARGED` since ABI 54 (264-KRN-0358, in round 253). Take the next free bit.
  - **The task's own #UD.** A native call registers an entry for the calling task's invalid-opcode fault. On #UD the kernel saves the thread's registers and resumes the thread at that entry. The runtime decodes `0f 05`, translates the call with native calls, and resumes the program itself, setting `rcx` and `r11`. A task that has not registered faults as today.

What moves out of the kernel compared with your plan:
- **The initial stack and auxv (point b):** the runtime builds them before it jumps to the program's entry.
- **A call that waits:** the runtime makes a native call that waits. No instruction is executed again, and the kernel keeps no Linux state.
- **The stack probe's `-EFAULT`:** the runtime answers it from its own record of the windows it made.
- **`clone` and `futex`:** they need not be `-ENOSYS`. They map onto ABI 51's threads and futex (650-KRN-0355), which reach `main` with round 253.

## 3. #UD or SYSCALL with `LSTAR`: #UD

- `EFER.SCE` stays clear, and nothing changes for any other task.
- The cost is an exception per call. Measure it in the prototype; `LSTAR` comes up again only with a measurement that needs it.
- With the translation in the runtime, the kernel's part is small. KRN expects well under 100 lines in all for both features, each recorded with its reason in `kernel/size-budget.json`.
- On aarch64 the registration is refused by name: Linux's `svc #0` is MIND's native entry there.

## 4. Lazy zero pages first, as a native feature: yes (000-KRN-0431)

- Pages past a writable segment's file size, above a threshold, are mapped on first touch.
- A native anonymous range of lazy pages extends 264-KRN-0357's mapping table; it is not a second mechanism. DEV's POSIX layer gains from it too.
- Each page is charged to the task's quota when touched. A touch past the quota ends the task with a named status, stated in `docs/profile`, never a hang (MC-3.13).

## For your prototype

- Keep the kernel translator only as reference material: it measures the table and its tests.
- The route to `main` is `linuxrt` plus 0430 and 0431.
- Base it on `main` once round 253 lands (ABI 54).
- Your point f stands as written: tested, not proved; no Rattle proof claimed on MIND (MC-12.2, MC-12.3, MC-12.9).
- Rattle's binaries and sources in tests need their entry in THIRD_PARTY.md.
