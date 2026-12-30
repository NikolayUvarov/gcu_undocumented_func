# 650-DEV-0002 — Freestanding Rust POSIX layer (`ports/posix/`) over `libmind`

**Type:** runtime library (`ports/posix/`) · **Owner:** `DEV` (`agy/650-DEV-0002-posix-core`) · **Priority:** P1 · **Status:** in progress (2026-12-11; Phase A implemented and verified in QEMU on `x86_64` and `aarch64`, Phase B blocked by `KRN` requests) · **Blocked by:** Phase B: [requests-KRN.md](requests-KRN.md) (`PT_TLS`, threads and futex in one address space, `262-KRN-0292` step 2 / `HEAP_MAX_BLOCKS` / private COW `mmap`, package-scoped helper spawning) · **Main task:** [650](650-building-on-the-target.md), stage 3; prerequisite of [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) · **Constitution:** MC-3.1, MC-3.3, MC-3.4, MC-11.1, MC-12.1, MC-12.3

## Problem

Ported programs ([264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md)'s Ladybird C++23/Rust components and [650](650-building-on-the-target.md)'s stage 3–4 tools) expect a C11 and POSIX call surface (`Core::System` in Ladybird wraps 88 POSIX calls, `poll` + self-pipe event loops, `socketpair` IPC, `mmap`, `pthread` and `thread_local`), while MIND Core's native programs remain `#![no_std]` Rust over `libmind`.

Under [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md)'s strict boundary rule:
- the OS's own directories hold **no C or C++** (verified by a tree check outside `ports/` and RP2040 bridge firmware);
- the POSIX compatibility layer itself is written in Rust over `libmind` (evaluating Redox's MIT-licensed `relibc` design and recording any third-party code in [THIRD_PARTY.md](../THIRD_PARTY.md)), linked into ported programs alone, with its sysroot C headers kept under `ports/posix/include/`.

Part of POSIX can be built and tested on **today's** `libmind` (ABI 46) immediately, whereas multi-threading, `PT_TLS`, private copy-on-write file mappings and application helper spawning require kernel capabilities that belong to `KRN` (MC-12.3: kept distinct, never stubbed as fake guarantees).

## Plan

### Directory boundary
- Everything lives under `ports/posix/` (`ports/posix/Cargo.toml` producing `libmind_posix.a`, `ports/posix/include/` holding the freestanding C11/POSIX headers for `ports/toolchain/`, and `ports/posix/tests/`). Nothing enters `kernel/`, `libmind/`, `02_build.sh` or any OS service directory.

### Phase A — Works on today's `libmind` (ABI 46, unblocked now)
1. **Process startup, environment and C runtime core:**
   - `_start(info: &'static BootInfo, mailbox: *mut SyscallMailbox)` initializing `libmind::sys`, checking `ABI_VERSION`, parsing `mind::process::args()` into `argc`/`argv`, maintaining an in-process `environ` table (`getenv`, `setenv`, `unsetenv`), `errno`, `exit` / `_exit` (`SYSCALL_EXIT`) and `abort`.
   - Pure-Rust `string.h`, `stdlib.h`, `stdio.h` buffered streams, `ctype.h`, `inttypes.h`, `math` (via `libm` in Rust, recorded in `THIRD_PARTY.md` if vendored).
   - Large ELF images up to `IMAGE_MAX = 512 MiB` ([262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md) step 1), stacks up to `STACK_MAX_BYTES = 8 MiB` via `PT_GNU_STACK` ([262-KRN-0164](../issues-done/262-KRN-0164-stacks-larger-than-64-kib.done)) and `.mind_request` memory quotas up to `1024 MiB`.
2. **File descriptors and filesystem over `mind::fs` (`vfs.wit` 2.x):**
   - Per-process descriptor table mapping `0`/`1`/`2` to console input/log (`SYSCALL_READ_INPUT` / `mind::process::log`) and `3..N` to `mind::fs::File`, `mind::fs::Dir`, sockets and in-process pipes/eventfds (`pipe`, `pipe2`).
   - `open`, `openat`, `close`, `read`, `pread`, `write`, `pwrite`, `lseek`, `dup`, `dup2`, `fcntl` (`F_GETFL`/`F_SETFL`/`F_DUPFD_CLOEXEC`), `stat`, `fstat`, `ftruncate`, `mkdir`, `unlink`, `rmdir`, `rename`, `opendir`/`readdir`/`closedir`, and user-space `getcwd`/`chdir` prefixing relative paths within the granted VFS scope (`SLOT_FILE` / `SLOT_VFS` / `SLOT_STOREFS` / `SLOT_OWN`).
3. **Heap and `mmap` subset over `mind::heap` and `mind::mem`:**
   - `malloc`, `free`, `calloc`, `realloc`, `posix_memalign` backed by `mind::heap::Heap`.
   - `mmap(MAP_ANONYMOUS | MAP_PRIVATE, PROT_READ | PROT_WRITE)` backed by `mind::mem::Pages` (with user-space arena sub-allocation so frequent small `mmap` calls do not immediately exhaust `HEAP_MAX_BLOCKS = 64`).
   - Read-only `mmap(PROT_READ, MAP_PRIVATE | MAP_SHARED, fd, offset)` backed by `mind::fs::File::fill` (`vfs.wit` 2.4) into a detached, sealed `CAP_READ` memory object (`mind::mem::Mapping`, up to `256 MiB`).
   - Any unsupported `mmap` flag (`PROT_EXEC`, writable `MAP_SHARED` file write-back) fails explicitly with `ENOTSUP` / `EACCES`.
4. **Clocks, timers and randomness:**
   - `clock_gettime(CLOCK_MONOTONIC)` via `SYSCALL_CLOCK`; `clock_gettime(CLOCK_REALTIME)` and `gettimeofday` via `idl/rtc.wit` cached through `mind::wallclock::WallClock`; `nanosleep` / `usleep` via `SYSCALL_WAIT`; `getrandom` / `arc4random_buf` via `mind::random::fill` (`SYSCALL_RANDOM`, ABI 42).
5. **Sockets and `poll` over `netstack` (`socket.wit` 2.x):**
   - `socket(AF_INET, SOCK_STREAM | SOCK_DGRAM)`, `connect`, `bind`, `listen`, `accept`, `send`, `recv`, `sendto`, `recvfrom`, `shutdown`, `getsockopt`/`setsockopt` (non-blocking flags), `getaddrinfo` (`socket::resolve`, plus `socket::ask` when configured), and `poll` / `select` multiplexing in-process pipes and non-blocking `socket.wit` handles with bounded IPC/sleep waits.

### Phase B — Awaits `KRN` prerequisites ([requests-KRN.md](requests-KRN.md))
1. **ELF `PT_TLS` and thread pointer (`FS.base` / `TPIDR_EL0`):** per-thread TLS block allocation from the ELF's `PT_TLS` template (`__tls_get_addr` / local-exec TLS) and per-thread `errno` / `pthread_key_create`.
2. **Threads in one shared address space + `futex`:** `pthread_create`, `pthread_join`, `pthread_detach`, `pthread_mutex_*`, `pthread_cond_*`, `pthread_rwlock_*`, `pthread_once` over kernel threads sharing one virtual address space and 32-bit word wait/wake (`futex`).
3. **Expanded VM mappings (`262-KRN-0292` step 2 + `mprotect` / COW):** higher block limits above `HEAP_MAX_BLOCKS = 64`, `PROT_NONE` guard pages and `mprotect` (`PROT_READ` <-> `PROT_READ | PROT_WRITE`, strictly W^X), lazy/COW private file mappings, and shared read-only ELF segments across instances.
4. **Package-scoped helper spawning and capability-passing `socketpair`:** `posix_spawn` / `waitpid` starting only the helper binaries named in the signed package manifest, passing attenuated IPC endpoints (`socketpair` + descriptor transfer over MIND capabilities, `264` step 4) and returning exit statuses via `TASK_WATCH`.

## Acceptance criteria

- [x] **Phase A (ABI 46):** `ports/posix/` builds `libmind_posix.a` for `x86_64-unknown-mind` and `aarch64-unknown-mind` with zero C/C++ in OS directories; single-threaded C11 (`posix_smoke.c`) and freestanding C++23 (`cxx23_smoke.cpp`) test binaries exercising file I/O, directory traversal, `malloc`/anonymous+read-only `mmap`, clocks, `getrandom`, pipes, `poll`/`select` and TCP sockets pass in QEMU on `x86_64` and `aarch64`.
- [ ] **Phase B (after `KRN` requests land):** multi-threaded C11, C++23 (`thread_local`, `std::thread`, `std::mutex`) and Rust `std` test programs, plus package-scoped `posix_spawn` + `socketpair` descriptor passing, pass in QEMU on `x86_64` and `aarch64` (MC-12.1).
- [x] Every unimplemented POSIX call (`pthread_create`, `fork`, `PROT_EXEC` / writable `MAP_SHARED` `mmap`) returns `ENOSYS` / `ENOTSUP` explicitly — never silent success (MC-12.3).

## Progress (2026-12-11)

- **Phase A implemented in `ports/posix/` (`#![no_std]` + `alloc` Rust over `libmind`, zero third-party code):**
  - Startup & runtime (`src/crt.rs`, `src/cxx_rt.rs`, `src/errno_c.rs`): `_start` -> `.init_array` global constructors -> `main(argc, argv, envp)` -> `pthread_key` 4-pass destructors -> LIFO `atexit`/`__cxa_atexit` -> stream flush -> `SYSCALL_EXIT`; `environ`/`getenv`/`setenv`/`unsetenv`; freestanding Itanium C++23 operators (`operator new`/`delete` including sized & over-aligned `align_val_t`, `__cxa_guard_*`, `__cxa_pure_virtual`).
  - Pure-Rust C11 library (`src/string_c.rs`, `src/ctype_c.rs`, `src/stdlib_c.rs`, `src/format_c.rs`, `src/stdio_c.rs`, `src/math_c.rs`): 16-byte-aligned `malloc`/`calloc`/`realloc`/`free`/`posix_memalign`/`aligned_alloc`, in-place heapsort `qsort`/`bsearch`, buffered `FILE` streams, `VaList` `printf`/`snprintf`/`fprintf`/`dprintf`/`asprintf`, `sscanf`, and pure-Rust IEEE-754 `<math.h>`.
  - Memory & `mmap` (`src/arena.rs`, `src/mem_c.rs`): 4 MiB page-bitmap `ArenaManager` sub-allocating `MAP_ANONYMOUS` mappings up to 1 MiB so `mmap`-heavy programs stay well below `HEAP_MAX_BLOCKS = 64` (verified with 80 simultaneous anonymous mappings on target and 120 in `tests/posix_host.rs`), plus hardware read-only `PROT_READ` file `mmap` (`File::fill` / `read_at` -> `MEM_DETACH` -> `CAP_MINT(CAP_READ)` -> `SYSCALL_MEM_MAP`).
  - Descriptors, VFS, pipes, clocks, entropy, sockets & single-thread `pthread` (`src/fd.rs`, `src/path_util.rs`, `src/pipe_buf.rs`, `src/time_c.rs`, `src/net_c.rs`, `src/pthread_c.rs`): 256-FD table within the granted VFS scope (`SLOT_FILE` / `SLOT_VFS`), 64 KiB in-process `pipe`/`pipe2`, `clock_gettime` (`CLOCK_MONOTONIC` & `CLOCK_REALTIME` via `WallClock`), `nanosleep`, `getrandom`, `AF_INET` TCP/UDP sockets + `getaddrinfo` + `poll`/`select` over `SLOT_NETWORK`, single-thread `pthread_once`/`pthread_mutex_*`/`pthread_rwlock_*`/`pthread_key_*`, and explicit `ENOSYS` on `pthread_create` and `fork` (MC-12.3).
  - Freestanding C11, POSIX, and C++23 headers added under `ports/posix/include/` (including `<mind/request.h>` for explicit `.mind_request` capability notes).
  - Extended by [650-DEV-0005](../issues-done/650-DEV-0005-setjmp-associative-stl-and-posix-helpers.done) and [650-DEV-0006](../issues-done/650-DEV-0006-cmake-cross-toolchain-wchar-and-cxx23-streams.done) with ABI-exact `<setjmp.h>` (`setjmp`/`longjmp`/`sigsetjmp`/`siglongjmp` on `x86_64` and `aarch64`), `<wchar.h>`/`<wctype.h>`/`<uchar.h>` UTF-8/UTF-16/UTF-32 conversions & `swprintf`, `<sys/utsname.h>` (`uname`), `fdatasync`, `umask`/`chmod`/`fchmod`, C-variadic `open`/`openat`/`fcntl` with single-process advisory range locks (`F_GETLK`/`F_SETLK`), single-threaded synchronous `<signal.h>` (`signal`/`sigaction`/`raise`/`sigprocmask` + `abort()` `SIGABRT`), `<getopt.h>` (`getopt_long`), `<fnmatch.h>`, `realpath`, `mkstemp`/`mkdtemp`/`tmpfile`, `<time.h>` (`mktime`/`strftime`/`difftime`), honest `<dlfcn.h>` static-PIE refusal (`MC-12.3`), and C++23 STL headers (`<tuple>`, `<unordered_map>`, `<unordered_set>`, `<map>`, `<set>`, `<deque>`, `<queue>`, `<stack>`, `<bit>`, `<charconv>`, `<system_error>`, `<chrono>`, `<iostream>`, `<sstream>`, `<fstream>`, `<filesystem>`).
- **Evidence (`MC-12.1`):**
  - Host tests: `tests/ports_boundary_host.rs` and `tests/posix_host.rs` PASS.
  - Target QEMU suite (`tests/qemu_smoke.py --suites posix`): PASS on **both** `x86_64` (`OVMF.fd`) and `aarch64` (`AAVMF_CODE.fd`), verifying zero faults and full kernel heap reclamation.
- **Remaining (Phase B):** awaits `KRN` prerequisites in [requests-KRN.md](requests-KRN.md) (`PT_TLS`, shared-address-space threads + `futex`, expanded VM block limit / COW `mmap`, package-scoped helper spawning).

## Related

[650](650-building-on-the-target.md), [650-DEV-0003](650-DEV-0003-cross-toolchain-and-std-target.md), [650-DEV-0004](../issues-done/650-DEV-0004-cxx23-containers-and-mixed-rust-ffi.done), [650-DEV-0005](../issues-done/650-DEV-0005-setjmp-associative-stl-and-posix-helpers.done), [650-DEV-0006](../issues-done/650-DEV-0006-cmake-cross-toolchain-wchar-and-cxx23-streams.done), [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md), [262-KRN-0179](262-KRN-0179-a-wait-on-a-shared-word.md), [requests-KRN.md](requests-KRN.md).
