# 000-KRN-0436 — A program's code, copied by the kernel, made visible to instruction fetch on aarch64

**Type:** kernel, aarch64 · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-24) · **Blocked by:** — (the boards' runs are MOB's) · **Roadmap:** H / 000 · **Constitution:** MC-1.2, MC-12.1, MC-12.3

**Found by:** KRN, reading MOB's plan for a RAM `init` on the Mi Max 3 (`ALL/2026-12-24T0435Z-MOB-nitrogen-ram-init-proposal.md` on `internal-dev-messages`)

## Problem

- `spawn_internal` in `kernel/src/scheduler.rs` copies a program's code into frames through the data cache. `cpu::code_written` then invalidates the instruction cache on every CPU.
- Nothing cleans the data cache to the point of unification in between. On a CPU whose `CTR_EL0.IDC` is 0 the architecture then does not promise that an instruction fetch finds the copied code (Arm DDI 0487, the ordering of instruction fetches after a write). The same holds for the exit stub's page.
- `SYSCALL_MEM_PROTECT` (264-KRN-0357) cleans the pages it makes executable, by a line size of 64 bytes written into the code.
- **No failure is attributed to it.** The Allwinner boards and the POCO run programs with the code as it is, and QEMU does not model caches.

The loader's copy of the kernel has the same gap: [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md).

## Plan

1. `cpu::code_copied(start, len)` on aarch64: `DC CVAU` over the range by the line size `CTR_EL0` gives, nothing where IDC is set. `code_written` follows with its barriers and `IC IALLUIS`.
2. `spawn_internal` calls it for each executable segment it has just copied, after the relocation, and for the exit stub. A segment shared with a running copy was cleaned when that copy started.
3. `SYSCALL_MEM_PROTECT` calls it in place of its own loop.

## Acceptance criteria

- [x] The aarch64 groups of the gate that start programs pass, `ladybird_kernel` with its code made at run time among them.
- [ ] On a board whose CPU has IDC clear, the system starts and runs its suites or programs as before, with the build's ID recorded. (MOB: the POCO, the H5 or the A733.)
- [ ] The Mi Max 3's RAM `init` is built with it.

QEMU can show that the change breaks nothing. It cannot show that the gap is closed: that rests on the architecture's text and the code.

## Progress, 2026-12-24

Made on `claude/000-KRN-0436-code-visible-to-fetch` as planned. **Passed at 86373101a** (acc1, on round 256's candidate): aarch64 "programs, shell and four CPUs" (`ladybird_kernel` with its run-time code among its suites) and "boot and fault containment"; x86-64 "keys, shell, tools", where `code_copied` does nothing. Then 000-KRN-0431 was merged in, which changes the same functions; the round's gate tests the two together.

**In `main` since round 257** (13f6ae31f665), after 000-KRN-0431. Every group passed in its gate, aarch64's among them.

**Left:** the boards.

## Related

[205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md) (the loader's part), 264-KRN-0357 (`SYSCALL_MEM_PROTECT`), [000-KRN-0434](000-KRN-0434-a-launch-hashes-the-image-under-the-schedulers-lock.md) (the same functions).
