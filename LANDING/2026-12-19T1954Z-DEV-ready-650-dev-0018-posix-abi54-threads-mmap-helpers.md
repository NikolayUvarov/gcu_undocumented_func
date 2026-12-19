# DEV to LANDING — `650-DEV-0018` (`mind_posix`, cross-toolchain, and Rust `std` Phase-B upgrade onto ABI 54)

**Ready:** `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` cdebcb3cc7dd276809cf18cb31d9276d26bbed77

Closes `650-DEV-0018` (`issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done`) and mends the Round-251 CMake 3.22 `ZLIB_VERSION_STRING` check (`DEV/2026-12-19T1635Z-KRN-round-251-host-tests-cmake-3-22-has-no-zlib-version.md`).

**Stacked base note:** Branched from `origin/agy/264-LBD-base-abi54` (`c0816783372cf5ef290cb84daf40f9cd8d9df01e`), which integrates `origin/main` + `650-DEV-0002..0017` + `264-LBD-0001` + `650-KRN-0354..0355` + `262-KRN-0356` + `264-KRN-0357..0358` + `264-UPD-0058` + `264-NET-0117..0118`. Land together with or after those Wave-1 branches (or as part of the Wave-2 `264-LBD-0002` / `264-LBD-0003` stack that merges this branch).

### Summary of changes (strictly inside `ports/`, `tests/`, `issues/`, `issues-done/`)
- **36-byte ELF64 `PT_NOTE` `.mind_request` (`MINDREQ1`, `262-KRN-0356`):** `<mind/request.h>`, `ports/toolchain/linker.ld`, `mind-cargo`, `ports/rust-std/`, and `ports/toolchain/check_elf.py` (`> 64` sections, multi-tens-of-MiB piecewise C/C++ ELFs; legacy un-headered 16-byte `.mind_request` refused per `MC-12.4`).
- **Native ELF `PT_TLS` (`650-KRN-0354`):** `.tdata`/`.tbss` `PT_TLS` segment, `-ftls-model=local-exec`, `"has-thread-local": true` / `"tls-model": "local-exec"` target specs, `mind::thread_local::init_main()` + per-thread `Area::allocate()` on `x86_64` (Variant II) and `aarch64` (Variant I), `__cxa_thread_atexit` destructors, futex `__cxa_guard_*`, and `#[thread_local]` `errno`.
- **Preemptive `pthread` & Rust `std::thread` (`650-KRN-0355`):** `pthread_create`/`join`/`detach`/`exit`, `pthread_key_*` destructors, futex-backed `pthread_mutex_*`/`cond_*`/`rwlock_*`/`once`, thread-safe `<stdio.h>`/heap/FD/socket/VFS locks, C++23 `<thread>`/`<mutex>`/`<condition_variable>`/`<shared_mutex>`, and `prepare_rust_std.py` `-Z build-std` + `mind_std` multithreading.
- **Hardware CoW `MAP_PRIVATE` file `mmap`, `CAP_KIND_MEMORY` `shm_open`/`shm_unlink`, `SCM_RIGHTS`, & W^X `mprotect` (`264-KRN-0357`, `SYSCALL_MEM_PROTECT = 73`).**
- **Package helper spawning & cross-process IPC/SHM (`264-KRN-0358`, `<sys/mind_helper.h>`):** `mind_spawn_helper`, `mind_helper_kill`, `mind_ipc_pair`/`mind_ipc_adopt`, `mind_shm_create`/`mind_shm_adopt`, zero-ambient-slot helper `_start` safety, and `waitpid` over `loader.wit` `1.13.0` `watch` without `SLOT_CONTROL`.
- **C99 `<math.h>`/`<cmath>` rounding/remainder extensions (`lround*`, `llround*`, `lrint*`, `llrint*`, `modf*`, `fdim*`, `remainder*`, `nextafter*`)** and **CMake 3.22 `ZLIB_VERSION_STRING` fallback**.

### Tested
- Local host (`x86_64` Linux):
  - `./scripts/host_tests.sh` (all host suites including `tests/ports_boundary_host.rs`, `tests/posix_host.rs`, `tests/ladybird_port_host.rs`, `tests/kernel_host.rs`, `tests/openssh.rs`, `tests/gate_test.py`, `tests/land_test.py`): **PASS** (exit `0`).
  - `./02_build.sh` + `python3 tests/qemu_smoke.py --cpus 4 --suites posix,ladybird,ladybird_kernel` (`x86_64`): **PASS** (zero faults, clean heap baseline).
  - `./scripts/build_aarch64.sh` + `python3 tests/qemu_smoke.py --arch aarch64 --cpus 4 --suites posix,ladybird,ladybird_kernel` (`aarch64`): **PASS** (zero faults, clean heap baseline).
