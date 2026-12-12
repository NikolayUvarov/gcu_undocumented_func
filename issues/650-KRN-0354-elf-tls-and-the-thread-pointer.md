# 650-KRN-0354 — ELF `PT_TLS` and the thread pointer: a program's thread-local storage

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [650](650-building-on-the-target.md) stage 2, [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) · **Constitution:** MC-3.3, MC-5.1, MC-12.4

**Asked by:** DEV, 2026-12-11, for 650-DEV-0002 phase B and 264; APP's part 2 of 2026-11-27 asked the same · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-KRN.md`

## Problem

- `kernel/src/elf.rs` refuses any image with a `PT_TLS` segment (`ELF INTERPRETER/TLS NOT SUPPORTED`).
- These need thread-local storage:
  - C++23's `libc++` and `libunwind`;
  - Rust's `std`, for `650`'s POSIX layer;
  - Ladybird, whose `WebContent` has a 15 KB `PT_TLS` template and uses `thread_local` 116 times.
- Nothing sets or keeps a user thread pointer. That is `FS.base` on x86_64 and `TPIDR_EL0` on aarch64.

## Plan

1. **The kernel takes one `PT_TLS` segment.** A second one, or one with an alignment that is not a power of two or is above a page, is refused with its own message.
2. **The program learns its template** (`vaddr`, `filesz`, `memsz`, `align`) from its start information, not by reading its own headers. Where it lives is part of this task's ABI version.
3. **The thread pointer becomes part of a task's saved state** on both architectures.
   - It is set by a call, or by `TPIDR_EL0` at EL0 where the architecture lets a task write it.
   - It is saved and restored on every switch, so no task sees another's value.
4. **The ABI version goes up.** A program built for the old one is refused with a message naming the versions, with no compatibility path (MC-12.4, AGENTS.md section 3).
5. **The layout is the program's runtime's choice** (variant I on aarch64, variant II on x86_64). The kernel only keeps the pointer and gives the template.

## Acceptance criteria

- [ ] A QEMU test program with a `thread_local` variable, on x86 and aarch64: its initial value is the template's, and a write is seen only by its own thread (with 650-KRN-0355, by two threads).
- [ ] Two tasks with different thread pointers on one CPU keep their own values across switches.
- [ ] An image with two `PT_TLS` segments is refused, and so is a misaligned one.
- [ ] The kernel's line budget is kept, or its rise is agreed in its own commit.

## Related

- [650-KRN-0355](650-KRN-0355-threads-in-one-address-space-and-a-wait-on-a-word.md): threads, each with its own thread pointer.
- [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md): APP's request, whose part 2 this and 0355 take.
