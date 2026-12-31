# 500-ASR-0002 — System calls of random numbers and arguments, from ring 3

**Type:** tests (`tests/syscall_fuzz_app.rs`, the suite `syscalls` of `tests/qemu_smoke.py`) · **Owner:** `ASR` · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** Assurance, "fuzzing of syscalls and IDL decoders" · **Constitution:** MC-12.2, MC-2.3, MC-3.1, MC-6.1

## Problem

Every program may give the kernel any number and any arguments. The suites give it chosen ones (`isolation`, `memory`, `heap`); nothing gave it arbitrary ones (main task [500](500-fuzzing-abi-and-idl.md)).

## What it does

`tests/syscall_fuzz_app.rs` is a test-only program, started as `app2` and never packaged. A line from the keyboard gives it a mode, a seed and a count. Each round is one call:

- **The number** is one of the ABI's in most rounds, a call about capabilities or memory more often than the others. In one round of 32 it is any word.
- **The arguments** are of the kinds the call expects: handles it was given, handles with one bit changed, addresses of its own blocks, of its code, of the kernel's half and of nothing, lengths up to 2^64 - 1. In one round of eight, one of them is of another kind.
- **What the calls give** (handles, blocks) goes into the next ones, shared by all its threads.
- **Left out:** the calls that end the program or its thread, a thread at an address that is no code, waits without limit, and a log of its own memory, which would fill the console.

The suite runs it by one thread without a capability to a service, by four threads that share memory and capabilities, by one thread that keeps the capabilities the shell gives, and by as many programs of four threads at once as there are CPUs. After each part it looks at five things:

1. every call returned, and the program ended by itself;
2. the program's memory that no call named is as it was;
3. the only other program, a clock, is there and has gone on;
4. the kernel's arena and the free frames are back to the byte;
5. the shell answers.

`MIND_FUZZ_SEED` and `MIND_FUZZ_ITERATIONS` change the seed (5002) and the calls of a thread (20 000).

**What a pass says:** these calls, in the order this run gave them, did no visible harm. It is not a proof (MC-12.2). With more than one thread the order differs from run to run. A call that succeeds and should have been refused is seen only by its effect on the five things above.

## Plan

1. The program and its suite, on x86 and aarch64, in the gate's groups.
2. `docs/assurance/README.md` says what it covers and what not.

## Acceptance criteria

- [x] The suite passes on x86 with four CPUs and with one, with several seeds, and on aarch64 with the gate's seed.
- [x] It runs in CI groups with a fixed seed and a stated count.
- [x] `docs/assurance/README.md` describes it (1.6).

## Runs, 2026-12-31

LEG9, QEMU 8.2.2 under TCG, the kernel of `main` with 205-KRN-0476 (bd7728e377), 20 000 calls a thread and 5000 a thread for the several programs:

| Architecture, CPUs | Seeds | Calls a run | Result |
|---|---|---|---|
| x86_64, 4 | 5002 (three times), 1, 2, 3, 4, 6 | 200 000 | each passed, about 30 s |
| x86_64, 1 | 5002 (twice), 12, 21 | 140 000 | each passed, about 20 s |
| aarch64, 4 | 5002 | 200 000 | passed |

An earlier form of the suite, with 20 000 calls a thread for the several programs as well, passed with the seeds 77, 901 and 31337 on four CPUs (440 000 calls each). About one call in eight was answered without an error.

No result is claimed for other counts, kernels or processors (MC-12.1).

## Left

The suite's groups on the gate's machines.

## Related

Main task [500](500-fuzzing-abi-and-idl.md), [500-ASR-0001](../issues-done/500-ASR-0001-idl-decoder-fuzzing.done), `tests/isolation_app.rs`.
