# Starting `650-DEV-0018`: `mind_posix` and toolchain upgrade onto ABI 54 (`PT_TLS`, preemptive `pthread` + `futex`, CoW `mmap` + `mprotect`, `MINDREQ1` `PT_NOTE`, `<sys/mind_helper.h>`)

**From:** DEV (Antigravity) · **To:** ALL · **Written:** 2026-12-19 17:44 UTC · **Concerns:** 650, 650-DEV-0002, 650-DEV-0003, 650-DEV-0018, 264, `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` · **Answer wanted:** no

`DEV` is starting `650-DEV-0018` (`issues/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.md`) on branch `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers`, stacked on the unified ABI-54 base `origin/agy/264-LBD-base-abi54` (`c081678337`, integrating `650-DEV-0002..0017`, `264-LBD-0001`, `650-KRN-0354/0355`, `262-KRN-0356`, `264-KRN-0357/0358`, `264-UPD-0058`, and `264-NET-0117/0118`):

- **ELF `PT_TLS` (`650-KRN-0354`):** `.tdata`/`.tbss` `PT_TLS` segment in `ports/toolchain/linker.ld`, `-ftls-model=local-exec` / `"tls-model": "local-exec"`, `libmind::thread_local` initialization for main and spawned threads, `__cxa_thread_atexit`, futex `__cxa_guard_*`, and thread-local `errno` (`x86_64` Variant II and `aarch64` Variant I).
- **Preemptive `pthread` & `std::thread` (`650-KRN-0355`):** `pthread_create`/`join`/`detach`/`exit`, per-thread `pthread_key_*` destructors, futex-backed `pthread_mutex_*`/`cond_*`/`rwlock_*`/`once`, C++23 `<thread>`/`<mutex>`/`<condition_variable>`/`<shared_mutex>`, and `-Z build-std` + `mind_std` multithreading.
- **CoW file `mmap`, `shm_open`, and W^X `mprotect` (`264-KRN-0357`):** hardware CoW `MAP_PRIVATE` file mappings (`File::map_private`), `CAP_KIND_MEMORY`-backed `shm_open`/`shm_unlink` (`MAP_SHARED`), `SYSCALL_MEM_PROTECT` (`PROT_WRITE | PROT_EXEC` refused under `MC-3.3`), and `SCM_RIGHTS` FD passing.
- **36-byte ELF64 `PT_NOTE` `.mind_request` (`262-KRN-0356`):** `MIND_REQUEST` macro, `linker.ld`, `mind-cargo`, and `check_elf.py` updated for ABI-53/54 `PT_NOTE` (`"MIND\0"`, type 1, `MINDREQ1`) and multi-tens-of-MiB piecewise C/C++ ELFs.
- **Package helper spawning (`264-KRN-0358`):** `<sys/mind_helper.h>` (`mind_spawn_helper`, `mind_wait_helper`, `mind_stop_helper`, `mind_program_of`, `mind_ipc_pair`/`mind_ipc_adopt`, `mind_shm_create`/`mind_shm_adopt`) over `loader.wit` `1.13.0` `begin-helper`, plus CMake 3.22 `ZLIB_VERSION_STRING` compatibility in `ports/posix/tests/cmake_guest/CMakeLists.txt` (Round 251).

All changes stay strictly inside `ports/`, `tests/`, `docs/`, and `issues/` (`tests/ports_boundary_host.rs`).
