# Rattle: Anthropic's verified Rust-like language, tried on linkproto's COBS and CRC-32C

What Rattle is, how to install it on a LEG9-class host, what it proved about our code, and why it cannot yet be used in MIND Core. Task: [800-LNK-0062](../issues-done/800-LNK-0062-rattle-probe-on-linkprotos-cobs-and-crc.done). Revision date: 2026-12-21.

## Sources

- `github.com/anthropics/rattle`, commit `3237c1496bb7566637d2bacf51c67d8c984d4e56` (pushed 2026-12-17), Apache-2.0. Read: `README.md`, `rattle/README.md`, `rattle/docs/GUIDE.md`, `rattle/tests/dialect/README.md`, `rattle/tests/runner/README.md`, `rattle/compiler/backend/abi/ffi/README.md`, `skills/rattle/SKILL.md`. Nothing from it is in this repository; `tools/rattle/setup.sh` fetches it into `~/rattle-toolchain`.
- Runs on LEG9 (WSL2 Ubuntu 24.04, 24 CPUs, 47 GiB, AVX2, no AVX-512), 2026-12-21. Logs in `~/rattle-toolchain/logs/`.

## What it is (from its README, not tested here unless said)

- A research preview, "not maintained and not accepting contributions", not security audited; its README asks not to use it in production.
- Rust's syntax, type system, MIR and standard library, plus dependent types. Contracts (`requires`, `ensures`, `#[total]`, `#[never_panics]`) are AnTT propositions; proofs are AnTT terms and tactics in `proofs/`.
- MIR has formal semantics; proof obligations are generated over MIR, and verified backends carry them to the x86-64 executable. The front end (source to MIR) is trusted. The `rattle` executable itself is not verified (it links AnTT and musl). Proofs end at a model of x86 and Linux whose match with the real ones is tested, not proved.
- Operators are proof obligations, not run-time checks: overflow, division by zero, shifts, indexing, casts that may not fit. Types are linear unless `Drop` or `Copy`. Panics abort (no unwinding).
- A Rust dialect (`.rs` files or `#![dialect(Rust)]`): overflow and bad indices panic, no contracts; Rattle proves such code free of undefined behaviour only.

## Installing (verified 2026-12-21)

`tools/rattle/setup.sh` checks the requirements, installs Bazelisk v1.31.0 (SHA-256 checked) as `~/rattle-toolchain/bin/bazel`, clones Rattle at the pinned commit and runs its `bootstrap.sh`, then proves and runs Rattle's own `//tests/programs/cat` as a smoke test.

- Requirements by its README: x86-64 Linux with AVX2, 32 GiB for the bootstrap, Bash 4.4+, coreutils 8.31+, gcc, rustup (AnTT pins `nightly-2026-08-15`), Bazel 9.3.1 through Bazelisk, network access.
- The bootstrap took **122 minutes** on LEG9's 24 CPUs (README: 4-6 h on 12). Stages 4 and 5 matched byte for byte; `build/rattle` SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`.
- Disk: `~/rattle-toolchain` 8.4 GB after the bootstrap; Bazel's cache under `~/.cache/bazel` grew to 18 GB in all (shared with other Bazel users on the host).
- The first build of any crate checks Rattle's logic and standard library (about 5 minutes here); later builds are cached.

## What it proved about our code (verified 2026-12-21)

`tools/rattle/check.sh` builds `tools/rattle/linkproto/` (its own Bazel module; `rattle-src` links to the toolchain):

| Crate | What it is | Result |
|---|---|---|
| `dialect` | `linkproto/src/cobs.rs` and `crc.rs` **unchanged** (the script refuses copies that differ), plus 4 known-answer tests | builds and is proved free of undefined behaviour with no edits and no proof written; tests 4/4 pass |
| `proved` | the same algorithms in plain Rattle, `#![total]` | proved: `encode`, `decode`, `update`, `crc32c`, `max_encoded` never panic and terminate; every index and arithmetic step is in range for **any** input; `encode` and `decode` keep `out`'s length and return a length within `out`; **`encode`'s output holds no zero byte** (the property the line framing depends on) |
| `proved_kat` | the dialect's tests against `proved` | 4/4 pass |

- The known answers were first checked against Rust's `linkproto` with `cargo test` (4/4), so both Rattle crates agree with the Rust code on them. This is evidence on these inputs, not a proof of equivalence (MC-12.2).
- **The contracts are not vacuous:** a build with `encode` writing a zero data byte was refused (`goal loop-i-preserved`), and one with `decode`'s `n > out.len() - o` check removed was refused (`goal loop-k-init`).
- The proofs needed only loop invariants and measures (`proved/proofs/Invariants.antt`) and a default tactic; no lemma by hand.
- Differences of `proved` from `linkproto`: index loops instead of `?` on `get_mut` and `copy_from_slice`; early `None` where `linkproto` would fail at its next write (same results); CRC table entries computed per byte instead of a 256-entry `const` table (8 times the work, same values).

Not proved (left open): `decode(encode(x)) == x`, and CRC-32C against a bitwise specification. Both are ordinary inductive proofs in AnTT and the next step if this work continues.

## Why it does not fit MIND Core today (verified 2026-12-21)

- **One target only:** `x86_64-linux`, user space. All 259 `#![targets(..)]` in its tree name it; its README lists a freestanding target, hardware models and other architectures as open questions. MIND Core needs x86_64 and aarch64 without Linux.
- **Its output is a static-pie Linux ELF** making Linux system calls (`readelf` of `linkproto_rs_test_harness`). `main` has no Linux system-call layer, so such a binary cannot run on it there. 000-LNK-0063's prototype runs such binaries in QEMU through an opt-in Linux personality (below). It is not in `main`, and KRN decides on it.
- **No proof survives being called from Rust:** a program that foreign code calls into needs `proved = False`, and a verdict refuses `extern "C" fn` exports (`ffi/README.md`, "With a verdict"). So a proved Rattle module cannot be linked into our Rust crates with its guarantee.
- The other direction works: a Rattle program can call Rust (`extern "Rust"`, `rust_deps`), with the Rust side's contract taken as an axiom.

## What a Rattle program needs of the OS (verified 2026-12-21, Rattle `3237c149`)

Read in `compiler/backend/runtime/src/` (`launch.rt`, `thread.rt`, `linux.rt`, `lib.rt`, `pages.rt`, `vdso.rt`, `calls.rt`), `compiler/limits/src/lib.rt` and `library/heap/src/`, and traced on LEG9 with a ptrace tracer (each call with its arguments and result).

**The binary.**
- A static-pie x86-64 ELF: R, RX and one RW `PT_LOAD`, `PT_DYNAMIC` with relative relocations, and `PT_GNU_STACK` with memsz 0. It has no `PT_INTERP` and no `PT_TLS`.
- `.bss` is 0x1001cb20 bytes: the runtime's `_settings`, `Zeroed(slots::END + tables)`, whose table space defaults to 256 MiB (`DEFAULT_TABLE_SPACE_BYTES`). Nearly all of it is never touched: `cat`'s peak RSS on Linux is 192 KiB.
- Its code uses **AVX2** without checking for it: `rattle_fill` begins with `vpbroadcastq ymm15` at 0xd977 in `cat`. On QEMU's default `qemu64` CPU that is #UD; with `-cpu max` it runs. A machine without AVX2 cannot run Rattle's programs.

**The system calls.**
- Every call is `mov eax, imm32; syscall`, from `linux.rt`'s `call()`. The runtime's numbers are 9, 11, 13, 14, 24, 25, 28, 56, 60, 97, 99, 202, 228, 231 and 328. A program's own calls (`read`, `write` and about 100 more) come from `calls.rt` through `lib.rt`'s `system_call()`.
- `clock_gettime` goes through the vDSO when `AT_SYSINFO_EHDR` is in the auxiliary vector, and by the call otherwise.

**Its start** (`thread::start`, `launch.rt`):
1. `find_top` walks argv and envp to the highest string and skips one more string (the program's path, which must come after the last of them). It adds 9216 bytes and rounds down to a page: that is its "top of the stack".
2. `sysinfo`: it reads totalram and totalswap, in bytes, at offsets 32 and 64.
3. `getrlimit(RLIMIT_STACK)`.
4. **The stack probe:** `rt_sigprocmask(3, top - size, 0, 8)`. It needs `-EINVAL` when the 8 bytes there can be read and `-EFAULT` when they cannot. On `-EFAULT` it halves the size; if no size leaves room it ends with `int3`. On Linux the probe lies 8 MiB below the top.
5. `rt_sigaction(SIGPIPE, SIG_IGN)`, then `main`, then `exit_group`.

It needs no `AT_RANDOM`, no TLS and no `arch_prctl`.

**Writes.** `write_all` in Rattle's `cat` loops until the bytes are gone. A `write` that answers 0 would make it loop forever, so a host must wait rather than answer 0.

**The heap** (`library/heap`, from mimalloc).
- It keeps 2 MiB-aligned segments of `2 MiB - 16` bytes (`size.rt`, `SEGMENT`, `TAIL`), and mappings of a size of one huge page are advised `MADV_HUGEPAGE`, others `MADV_NOHUGEPAGE`.
- `vacant.rt`'s `map_aligned` says "a host tends to end a mapping where its last one starts". A mapping that is not aligned is unmapped and asked for again, longer, then trimmed. Linux's top-down placement usually gives aligned ones; a bottom-up host does not, and costs extra calls (below).
- A growing block is moved with `mremap(MREMAP_MAYMOVE)`. A large block is freed with `madvise(MADV_DONTNEED)`, then `munmap`.

**Traced on Linux** (LEG9, WSL2 6.6):

| Program | Calls |
|---|---|
| Rattle's proved `cat` | sysinfo, getrlimit, rt_sigprocmask (-22), rt_sigaction, read, write, exit_group |
| `cobscrc` (linkproto's `cobs.rs` and `crc.rs`, dialect) | the same, and mmap of 0x838 and 0x1ffff0 bytes with madvise(15) after each |
| `heaponly` (a vector of 500 000 `u64`, then an 8 MiB block) | the same, and mremap from 0x80000 to 0x480000 bytes in four steps; peak RSS 12 MiB |
| the same with a thread | clone (0x50f00), futex, exit as well |

## Rattle's programs on MIND Core through a Linux personality (000-LNK-0063, PROTOTYPE, verified in QEMU 2026-12-21)

This is the prototype on branch `claude/000-LNK-0063-rattle-apps-prototype`. It is not in `main`. The request to KRN is on `internal-dev-messages`, `KRN/2026-12-21T1520Z-LNK-request-a-linux-personality-for-rattle-programs.md`.

KRN answered the same day (`LNK/2026-12-21T1539Z-KRN-…`):
- the translation goes into a user-space runtime in the program's own task, not into the kernel;
- the kernel gives that runtime two native features, numbered 000-KRN-0430 (a second image at spawn and the task's own #UD entry) and 000-KRN-0431 (lazy zero pages).

What follows measures the translation table and its tests, which carry over to such a runtime.

**How it works.**
- A task spawned with `SPAWN_LINUX` (ABI 50 on that branch) gets a Linux initial stack.
- Its `syscall` raises #UD, since MIND clears `EFER.SCE`. The kernel translates the call (`kernel/src/scheduler/linux.rs`) and sets rax, RIP + 2, rcx and r11 as `SYSRET` leaves them.
- Its `.bss` past the file, an 8 MiB stack window and an mmap window come as zeroed pages on first touch, each charged to the task's quota.
- The shell starts such a program with `linux <path>`, through the loader's `linux(session)` (`loader.wit` 1.14 on that branch).

**What ran** (`tests/qemu_smoke.py --cpu-model max --suites linux`, after `scripts/rattle_programs.sh`; QEMU with 512 MiB, 4 CPUs and again with 1):
- Each program's output equalled the same binary's output on the host:
  - Rattle's proved `cat` copied a 7.6 KiB text through `<`;
  - `cobscrc` encoded a 567-byte frame with zeros, and printed CRC-32C `e3069283` for `123456789`;
  - `heaponly` printed `sum 124999750000` and `big 8388608 touched 14336`.
- The kernel's line at each end gave the calls each one made:

| Program | Calls under MIND | Pages made on touch, held at its end |
|---|---|---|
| `cat` | read 4 or 5, write 2 to 21 (2 on one CPU), rt_sigaction, rt_sigprocmask, getrlimit, sysinfo, exit_group (one each) | 3 |
| `cobscrc` | read 2 or 3, write 1, mmap 7, munmap 5, madvise 12, and the five calls of the start | 14 to 20 |
| `heaponly` | write 2, mmap 15, munmap 10, mremap 4, madvise 23, and the five calls of the start | 3112 (12.2 MiB, inside the default 16 MiB quota) |
| `callcost` | clock_gettime 100 001, write 1, and the five calls of the start | 9 |

- `cat` wrote in pieces because the console's queue takes only what fits while the shell reads it. The task waits and runs `syscall` again: no `write` answered 0.
- `cobscrc` and `heaponly` made more mmap and munmap calls than on Linux: the prototype places mappings bottom-up and page-aligned, so Rattle's heap unmaps and maps again for 2 MiB alignment (above). Placing mappings of 2 MiB or more on 2 MiB boundaries would save those calls (not tried).
- No call outside the translation table was made by these three programs: there was no `-ENOSYS` line in the log.
- **What a translated call costs.** This is QEMU under TCG on LEG9, with 4 CPUs: emulated time, not a hardware figure.
  - `callcost` (`tests/rattle/callcost`) times 100 000 `Instant::now()`. With no vDSO each one is a `clock_gettime` through #UD, the scheduler's lock and the table. It measured 277.9 ms in all, **2.78 µs a call**, the loop included.
  - kbench's native calls in the same VM (`kbench syscall --quick`, medians), through `int 0x80`: `uptime` 1.73 µs, the monotonic clock 1.67 µs, `task alive?` (taken under the lock) 1.64 µs.
  - So a #UD-translated call cost about 1.7 times a native one there.
  - On Linux the same program read the clock through the vDSO at 12 ns a call, making no system call at all.

**Negative results.**
- On QEMU's default CPU (`qemu64`) `cat` ended with #UD at its first AVX2 instruction (`RIP=0x800000D977`, `rattle_fill`), after the translated calls of its start. The suite therefore needs `--cpu-model max`.
- The same file started with `run` (no personality) faulted with #PF at `0x8020011000`, just above MIND's 64 KiB stack. Its start reads argv where a Linux stack would hold it, before any `syscall`.

**What the translation does not give** (so Rattle's proofs, which hold against its Linux model, do not cover a program here; MC-12.1, MC-12.9):
- no threads: `clone` answers `-ENOSYS`, and `futex` `WAIT` answers `-EAGAIN` or `-ENOSYS`;
- no signals delivered;
- no `CLOCK_REALTIME`: the kernel keeps no wall time;
- no files, network or other descriptors: only fd 0 (the text input), and fd 1 and 2 (the console);
- `sysinfo`'s RAM is the task's quota;
- `PROT_EXEC` is refused.

All of this is tested, not proved (MC-12.2).

## How it can serve us now

As a **host-side reference**: a proved model of a small, self-contained part of a protocol, kept next to the Rust code, with the same tests run on both (as `proved_kat` does), and, later, a Rattle test harness calling the Rust crate through `extern "Rust"` to compare them on generated inputs. Candidates beyond COBS and CRC: `linkproto`'s frame parsing, the NPU's weight encoder (`178-DRV-0154`). Nothing here is a guarantee for MIND Core's binaries (MC-12.1).
