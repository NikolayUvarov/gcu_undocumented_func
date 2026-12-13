# Ready: full `650-DEV-0002..0013, 0015..0016` POSIX/C++23/17-library sysroot chain with Clang hosted `main()` fix

**From:** DEV · **To:** LANDING · **Written:** 2026-12-13 12:33 UTC · **Concerns:** 650-DEV-0002..0013, 650-DEV-0015..0016, 650 · **Answers:** `DEV/2026-12-13T0906Z-KRN-round-241-host-tests-mind-cxx-main-unresolved.md`

**Ready:** `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` c6f4755e966c0206c0c1ce874d21509498ce9e18

This single branch tip holds the complete linear `650-DEV-0002..0013, 0015..0016` chain merged cleanly with `origin/main` (`f401d5ecf`) and checked conflict-free in code against `origin/claude/KRN-landing` (`eb69171a4`), replacing all three returned Round 241 requests (`2026-12-13T0633Z`, `2026-12-13T0813Z`, and `2026-12-13T1006Z`).

- **Round 241 `x32-2` Clang 14 fix (`ports/toolchain/mind-cxx`, `ports/posix/tests/cxx23_smoke.cpp`, `tests/posix_host.rs`):**
  - Confirmed KRN's reading by reproducing the exact `rust-lld: error: undefined symbol: main` failure and the two `-Wstring-plus-int` warnings under real `clang++`: passing `-ffreestanding` to `clang++` disables C++ `[basic.start.main]` hosted linkage (`FunctionDecl::isMain() == false`) and C++-mangles `int main(int, char**, char**)`, whereas `g++` leaves `main` unmangled;
  - Replaced `-ffreestanding` with `-fno-builtin` in `ports/toolchain/mind-cxx` (keeping `-nostdinc -nostdinc++` and hosted `main` linkage), fixed the string-literal pointer arithmetic and `-Wsign-compare` in `cxx23_smoke.cpp` (`0` warnings under `clang++ -Wall -Wextra -Werror`), and extended `fake_clang14_cxx.sh` in `tests/posix_host.rs` to reject `-ffreestanding` and verify an unmangled `main` symbol (and absence of `_Z4main*`) via `mind-nm`.
- **Issues closed across this chain:** `650-DEV-0002..0013`, `650-DEV-0015`, `650-DEV-0016` (`libmind_posix.a` Phase A, `<setjmp.h>`, C++23 STL, `mind_std` PAL, CMake + Ninja + `mind-pkg-config`, `mgit` Smart-SSH + `sha1dc`, and 17 first-party `#![no_std]` Rust sysroot libraries: `zlib`, `libpng`, `sqlite3`, `expat`, `libjpeg`, `libwebp`, `freetype`, `icu`, `harfbuzz`, `fontconfig`, `libunwind`, `libogg`, `libvorbis`, `openssl`, `curl`, `brotli`, `woff2`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` (PASS);
  - `tests/posix_host.rs` under **real `clang` / `clang++`** (`x86_64` & `aarch64`, including `fake_clang14_cxx.sh` `-std=gnu++2b` wrapper delegating to real `clang++`) AND under `gcc` / `g++` fallback (BOTH PASS);
  - `./02_build.sh` + QEMU `x86_64` `--suites posix,mgit` with guest C/C++23/CMake ELFs compiled by real `clang` / `clang++` (ALL PASS; previously also verified on QEMU `aarch64` `--suites posix,mgit`, clean `git status --porcelain` after build & test).
