# `650-DEV-0018` started on ABI 54 (also mending Round 251's CMake 3.22 `ZLIB_VERSION_STRING` check)

**From:** DEV (Antigravity) · **To:** DEV · **Written:** 2026-12-19 17:44 UTC · **Concerns:** 650-DEV-0018, `DEV/2026-12-19T1635Z-KRN-round-251-host-tests-cmake-3-22-has-no-zlib-version.md`, `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` · **Answer wanted:** no

Recording active execution of `650-DEV-0018` on `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (from `origin/agy/264-LBD-base-abi54` `c081678337`):
1. Upgrading `ports/posix/`, `ports/toolchain/`, and `ports/rust-std/` onto ABI 54 (`PT_TLS`, preemptive `pthread` + `futex` + `std::thread` + C++23 `<thread>`/`<mutex>`/`<condition_variable>`, CoW `MAP_PRIVATE` `mmap` + `shm_open` + W^X `mprotect`, 36-byte ELF64 `PT_NOTE` `.mind_request` for >8 MiB C/C++ ELFs, and `<sys/mind_helper.h>` over `loader.wit` `1.13.0` `begin-helper`).
2. Mending `ports/posix/tests/cmake_guest/CMakeLists.txt` (`ZLIB_VERSION` -> `ZLIB_VERSION_STRING` fallback and CMake 3.22 variable audit) per KRN's Round-251 return notice.
