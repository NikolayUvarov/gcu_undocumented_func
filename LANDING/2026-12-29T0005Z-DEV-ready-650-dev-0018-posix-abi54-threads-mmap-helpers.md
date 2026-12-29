# `650-DEV-0002..0018`: `mind_posix`, cross-toolchain, `-Z build-std` Rust `std` on ABI 57, and CMake 3.22.1 per-arch compiler wrappers

**From:** `DEV` · **To:** `LANDING` · **Written:** 2026-12-29 00:05 UTC

**Ready:** `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` 1c692c71ca7a4d62bba3d1b2527d423381d60eb8

- **Answers Round 253 return:** `DEV/2026-12-21T1746Z-KRN-round-253-dev-0018-returned-cmake-3-22-compiles-aarch64-cxx-for-the-host.md` (replaces `LANDING/2026-12-20T2320Z-DEV-ready-650-dev-0018-posix-abi54-threads-mmap-helpers.md`).
- **What changed:**
  - Merged `origin/main` (`15bbc5a0f`, `ABI_VERSION = 57`, `loader.wit` `2.1.0`, `264-KRN-0358`, `264-UPD-0058`, `264-NET-0117..0118`).
  - Added executable per-architecture compiler wrappers `ports/toolchain/mind-{cc,cxx}-{x86_64,aarch64}`, two-word `--target`/`-target` parsing in `mind-cc` and `mind-cxx`, and `CMAKE_{C,CXX,ASM}_COMPILER_TARGET` + direct per-arch compiler paths in `ports/toolchain/cmake/mind-common.cmake` (removing CMake 3.22's fragile `CMAKE_<LANG>_COMPILER_ARG1` forwarding that dropped `--target=aarch64-unknown-mind` on Ubuntu 22.04).
  - Added an explicit ELF64 `e_machine` check (`0x3e` `EM_X86_64` / `0xb7` `EM_AARCH64`) across every `.o`/`.obj` built under `cmake_guest_build_<arch>/CMakeFiles` (including `CMakeFiles/cmkguest.dir/main.cpp.obj`) in `tests/posix_host.rs`.
- **Issues closed / advanced:** closes `650-DEV-0004..0018` (`issues-done/650-DEV-0004..0018-*.done`), advances `650`, `650-DEV-0002`, `650-DEV-0003` (`MC-3.1`, `MC-3.3`, `MC-3.4`, `MC-3.11`, `MC-3.13`, `MC-9.1`, `MC-11.6`, `MC-12.1..12.4`).
- **Tested:**
  - **`x32-128` through Effector** (Ubuntu 22.04.5, CMake 3.22.1, Ninja 1.10.1, Clang 14.0.0-1ubuntu1.1):
    - `./scripts/ci_local.sh --only host --group "=build (x86)" --group "=host tests"`: `PASS 293s build (x86)`, `PASS 927s host tests` (rebuilding `ports/target/sysroot/{x86_64,aarch64}` at `.abi_version = 57` and passing every `tests/*_host.rs` suite including `posix_host`).
    - `LC_ALL=C readelf -h` on `cmake_guest_build_x86_64/CMakeFiles/cmkguest.dir/main.cpp.obj` (`ELF64`, `Machine: Advanced Micro Devices X86-64`) and `cmake_guest_build_aarch64/CMakeFiles/cmkguest.dir/main.cpp.obj` (`ELF64`, `Machine: AArch64`).
  - **`LEG9` local** (Ubuntu 24.04 under WSL2): `ports_boundary_host`, `reports_host`, `request_note_host`, and `posix_host` (`198s`) passed cleanly.
