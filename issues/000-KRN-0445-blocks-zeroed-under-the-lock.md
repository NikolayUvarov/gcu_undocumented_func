# 000-KRN-0445 — A program's blocks of up to 64 MiB are zeroed under the scheduler's lock, a byte at a time

**Type:** kernel, libmind · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-5.4, MC-12.1

**Found by:** KRN, from round 258's gate; the same stall was reported by LNK (`LANDING/2026-12-24T1528Z-LNK-ready-000-krn-0430-runtime-and-own-ud.md`)

## Problem

- **What was seen.** "x86: RAM above 4 GiB" failed once on x32-2 (round 258, 2026-12-24 22:29 UTC, candidate 71a9ab02d138): after `run memtest fill &` the shell gave no prompt within 8 s. Alone the group passed. LNK saw `logs` unanswered for 8 s at the same place once on LEG9, and not again in 22 runs.
- **What the record shows** (`mind-core-stuck-3521724-1.log`: every CPU's registers when the wait ran out). CPU 2 is in the kernel's `memset`, 16 MiB long, about 6 MiB in, and holds the scheduler's lock. The other three CPUs wait for that lock. In the tasks' states, `compositor`, `tls`, `ssh`, `windows` and the shell are ready and do not run. 2.8 s later they wait for requests again: the machine was slow, not stuck.
- **Why the shell waits.** `ALLOC` zeroes a block after its CPU has let go of the lock only above `ZERO_APART`, 64 MiB (262-KRN-0160). `memtest fill` takes 64 blocks of 16 MiB one after another, each zeroed under the lock. Meanwhile no CPU can switch tasks or finish a system call.
- **Why it took so long this time.** `memset`'s loop crosses the end of a page in that kernel (0x55ff0 to 0x56020). QEMU's TCG cannot chain such a loop with itself, and zeroing is more than ten times slower. Any change of the kernel moves the function, so this comes and goes with the layout. On a machine it makes no such difference.

  `big_memory_check` alone, x86-64, QEMU 8.2.2 under TCG, 4 CPUs, 6 GiB, this session's container, nothing else running:

  | Kernel | One GiB filled | The shell waits at most |
  |---|---|---|
  | `main` 062ed5822c, the loop within a page | 1.6 s | 1.22 s |
  | the candidate 71a9ab02d138, the loop across a page's end | 16.6 and 21.3 s | 16.47 and 21.23 s |
  | the candidate, `memset` moved by 64 bytes of nop | 1.7 s | 1.49 s |

- **LNK's stall** is not explained by the page: the loop lies within one in 604e43cf1. The wait for the lock is the same, and nothing shows what made it 8 s there.
- **It is slow besides.** The kernel's `memset` and `memcpy` write one byte a store, and `libmind`'s are the same, so every copy and fill in every program is too.

## Plan

1. Zero every block above 256 KiB without the lock, by the path the large blocks take.
2. `memset`, `memcpy`, `memmove` and `memcmp` by words of 8 bytes, one file for the kernel and `libmind` (`common/mem_words.rs`).
3. Those functions within one page of the kernel, by its linker script, whatever else changes.
4. Say in `big_memory_check` how long the shell waited behind the fill.

## Acceptance criteria

- [x] Behind `memtest fill` the shell answers sooner than with the kernel before, by the same measurement on the same machine.
- [x] The word functions agree with the byte ones for every alignment and length, overlaps included (`tests/mem_words_host.rs`).
- [ ] The kernel builds on x86, aarch64 and wasm64 within its budget, and the kernel's groups pass on both architectures (the next round's gate).
- [x] `docs/profile/clocks.md` and `docs/api` name the new boundary.

## Progress, 2026-12-24

Made on `claude/000-KRN-0446-a-windows-size-before-its-title` (on round 258's candidate; the first commit also on `claude/000-KRN-0445-blocks-zeroed-without-the-lock`):

- **The boundary** is 256 KiB. A block above it is taken and charged under the lock, zeroed without it, and mapped under it again.
- **A fault in that path, found on the way.** A block that found no place after it was zeroed gave its slot in the task's table back twice, in `place` and in `unreserve`. Only blocks above 64 MiB went that way before. Now once, with a unit test that failed before.
- **The word functions,** measured on this session's host (a Xeon at 2.1 GHz, native, not QEMU and not a board), ns a call:

  | Bytes | copy: byte, word | fill: byte, word |
  |---|---|---|
  | 8 | 3.1, 3.2 | 2.2, 2.9 |
  | 64 | 12.4, 4.0 | 10.5, 3.7 |
  | 1024 | 171, 28 | 162, 23 |
  | 4096 | 686, 116 | 638, 85 |
  | 1 MiB | 226,000, 48,000 | 168,000, 25,000 |

- **Not the compiler's own functions.** They use `rep` on x86. It is quicker from about 1 KiB on, but a call costs 17 to 28 ns however short it is.

- **Behind the fill,** by the measurement above: a GiB is filled in 1.1 s and the shell waits at most 0.38 s. With four busy programs on the host's four CPUs: 1.8 and 2.0 s, and 0.78 and 0.84 s.
- **The functions' page:** at 0x1000 of the kernel's image, 1.7 KB on x86-64 and 3.1 KB on aarch64.

- **Passed in this session's container** (x86-64, QEMU 8.2.2 under TCG): the suites `busy`, `smp`, `isolation`, `heap` and `ladybird_kernel` on 4 CPUs, the same but `busy` on 1 CPU, `bigmem` with 6 GiB, and the whole `wm` suite. The kernel builds for aarch64 and wasm64.

**In `main` meanwhile:** round 258's kernel has the slow loop, so under QEMU "x86: RAM above 4 GiB" may fail there, and any large block takes about 17 s a GiB. This change ends it.

## Progress, 2026-12-25: on the gate's machines, at a1cde235cd (QEMU, TCG)

| Machine | Group | Result |
|---|---|---|
| x32 | x86: RAM above 4 GiB | PASS, 1570 s; behind the fills the shell waited at most 0.2 and 0.24 s |
| acc2 | x86: files and block writes | PASS, 1829 s |
| acc2 | x86: keys, shell, tools (`windows` among them) | PASS, 1119 s |
| acc1 | aarch64: programs, shell and four CPUs | PASS, 634 s |
| acc1 | aarch64: RAM, ACPI and PCI above 4 GiB | PASS, 236 s; the shell waited at most 0.2 and 0.23 s |
| x32-2 | host tests | PASS, 3151 s ([000-KRN-0450](000-KRN-0450-the-gates-own-test-side-by-side.md)) |

**Left:** the other groups, in the next round's gate; a board's figure.

## Related

[262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done), [262-KRN-0165](../issues-done/262-KRN-0165-the-boot-cpu-keeps-its-tick-while-it-zeroes.done), [262-KRN-0348](../issues-done/262-KRN-0348-tasks-leave-a-cpu-that-zeroes.done), [000-KRN-0438](000-KRN-0438-a-new-programs-screen-is-zeroed-under-the-schedulers-lock.md) (the same for a new program's screen).
