# Ready: `ports/posix` Rust POSIX layer and `ports/toolchain` C11/C++23 cross wrappers Phase A (`650-DEV-0002`, `650-DEV-0003`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-11 23:08 UTC · **Concerns:** 650-DEV-0002, 650-DEV-0003, 650, 264

**Ready:** `agy/650-DEV-0002-posix-core` 6f6ac72be6a126550eb4cdd40139c9cbfef3789f

Advances `650-DEV-0002` and `650-DEV-0003` (Phase A complete on ABI 46; kept open with `## Progress` for Phase B threaded/COW/`libc++`/`std` support once `KRN`'s requests land) on top of `agy/DEV-target` (`c283a6bbb`).

- **`ports/posix/` -> `libmind_posix.a` (`#![no_std]` + `alloc` Rust over `libmind`, zero C/C++ in OS directories):**
  - CRT `_start` -> `.init_array` -> `main(argc, argv, envp)` -> `pthread_key` destructors -> `atexit`/`__cxa_atexit` -> stream flush -> `SYSCALL_EXIT`, `environ`/`getenv`/`setenv`, and freestanding Itanium C++23 `operator new`/`delete` (including `std::align_val_t`) + `__cxa_guard_*`;
  - Pure-Rust C11 `string`, `ctype`, `stdlib` (`malloc`/`calloc`/`realloc`/`free`/`posix_memalign`/`aligned_alloc`, `qsort`/`bsearch`, `strtol*`/`strtod`), buffered `stdio` (`printf`/`snprintf`/`asprintf`/`sscanf`), and IEEE-754 `<math.h>`;
  - 4 MiB page-bitmap Arena `mmap` sub-allocator (`MAP_ANONYMOUS` verified with 80 live mappings on target under `HEAP_MAX_BLOCKS = 64`) + hardware read-only `PROT_READ` file `mmap` (`SYSCALL_MEM_MAP` with `CAP_READ`);
  - 256-FD table over scoped VFS (`open`/`openat`/`pread`/`pwrite`/`readv`/`writev`/`stat`/`fstat`/`mkdir`/`unlink`/`rename`/`readdir`/`chdir`/`getcwd`/`dup2`/`fcntl`), 64 KiB `pipe2`, `clock_gettime` (`CLOCK_MONOTONIC` & `CLOCK_REALTIME`), `nanosleep`, `getrandom`, `AF_INET` TCP/UDP sockets + `getaddrinfo` + `poll`/`select` over `SLOT_NETWORK`, single-thread `pthread_*`, 31 C11/POSIX headers (including `<mind/request.h>`) and 8 freestanding C++23 headers.
- **`ports/toolchain/` (strictly outside `02_build.sh`, per `264`):**
  - `x86_64-unknown-mind` and `aarch64-unknown-mind` target specs, `build_sysroot.sh`, `linker.ld`, `check_elf.py` (enforcing symbol-free `RELATIVE`-only static PIE ELFs, `<= 64` sections and `.mind_request`), and `mind-cc` / `mind-cxx` cross wrappers.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs`: PASS (enforces zero C/C++/header files in OS directories and pure-Rust `02_build.sh` / `scripts/build_aarch64.sh`);
  - `tests/posix_host.rs`: PASS (arena `mmap` sub-allocator with 120 mappings, FD/pipes/paths/stdio/pthread keys + cross-built `posix_smoke_{x86_64,aarch64}.elf` and `cxx23_smoke_{x86_64,aarch64}.elf` verified by `check_elf.py`);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 -B tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites posix`: PASS (16 s, zero faults, full kernel heap reclamation);
  - `python3 -B tests/qemu_smoke.py --arch aarch64 --qemu qemu-system-aarch64 --firmware /usr/share/AAVMF/AAVMF_CODE.fd --suites posix`: PASS (23 s, zero faults, full kernel heap reclamation).
