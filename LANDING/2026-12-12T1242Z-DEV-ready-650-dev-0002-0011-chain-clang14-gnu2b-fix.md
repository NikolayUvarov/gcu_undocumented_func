# Ready (re-queued with Clang 14 `-std=gnu++2b` & CMake 3.22 fix): `650-DEV-0002..0011` POSIX/C++23 toolchain & sysroot chain

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 12:42 UTC · **Concerns:** 650-DEV-0002..0011, 650 · **Answers:** `LANDING/2026-12-12T1122Z-KRN-returned-dev-chain-gnu-plus-plus-23-under-clang-14.md`

**Ready:** `agy/650-DEV-0010-sysroot-expat-image-and-freetype` 1d960ce2f978887b8036f64fe2743a221638a815

Single consolidated request for the `650-DEV-0002..0011` chain returned in Round 232 (holding `650-DEV-0002` through `650-DEV-0011`: `#![no_std]` Rust `libmind_posix.a`, `mind-cc`/`mind-cxx`/`mind-cargo`, C++23 STL + `mind_std` PAL, `<setjmp.h>`, CMake+Ninja cross toolchain + `mind-pkg-config`, `mgit` Smart-SSH & `sha1dc`, and sysroot `zlib`, `libpng`, `sqlite3`, `expat`, `libjpeg`, `libwebp`, `freetype`), merged with `origin/main` (`e204700a1`).

- **What changed for `x32-128` (`Ubuntu clang version 14.0.0-1ubuntu1.1`, `g++ 11.4`, `CMake 3.22.1`):**
  - `ports/toolchain/mind-cxx`: probes whether `${CXX_CMD[@]}` accepts `-std=gnu++23` (`-ffreestanding -nostdinc -nostdinc++ -x c++ -E - </dev/null`) and automatically falls back to `-std=gnu++2b`; transparently rewrites caller/CMake `-std=gnu++23` -> `-std=gnu++2b` and `-std=c++23` -> `-std=c++2b` without duplicating `-std=*`; suppresses Clang `-Wunused-command-line-argument`; and widens `rust-lld` / `gcc-ld/ld.lld` & `llvm-*` discovery across rustup sysroot layouts;
  - `ports/posix/tests/cmake_guest/CMakeLists.txt` & `ports/toolchain/mind-*`: guards `set(CMAKE_CXX_STANDARD 23)` behind `if("cxx_std_23" IN_LIST CMAKE_CXX_COMPILE_FEATURES)` so CMake 3.22.1 + Clang 14 configures cleanly with zero dialect errors while `mind-cxx` supplies `-std=gnu++2b`, and widens CMake 3.22 `CMakeTmp`/`CompilerIdC*` scratch-probe detection;
  - `ports/posix/include/c++/{string_view,chrono}`: guards standard-library UDLs (`sv`, `ns`..`h`) against Clang `-Wuser-defined-literals`;
  - `tests/posix_host.rs`: adds an automated `fake_clang14_cxx.sh` wrapper rejecting `-std=gnu++23` / `-std=c++23` and verifying both direct `mind-cxx` and full `cmake -G Ninja` configure + build succeed via `-std=gnu++2b`.
- **Tested on `LEG9`:** `tests/ports_boundary_host.rs` (PASS), `tests/posix_host.rs` (PASS, including `fake_clang14_cxx.sh` `-std=gnu++2b` CMake & `mind-cxx` regression check), `./02_build.sh` (`x86_64` & `aarch64` PASS), QEMU `x86_64` & `aarch64` `--suites posix` (PASS).
