# Ready: CMake + Ninja cross toolchain, `<wchar.h>`/`<uchar.h>`, and C++23 `<chrono>`/streams/`<filesystem>` (`650-DEV-0006`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 02:17 UTC · **Concerns:** 650-DEV-0006, 650-DEV-0002, 650-DEV-0003, 650, 264

**Ready:** `agy/650-DEV-0006-cmake-wchar-and-streams` 7660ee3e0f27d2d2b08b27dbe6299259dfd9ad20

Closes `650-DEV-0006` (`issues-done/650-DEV-0006-cmake-cross-toolchain-wchar-and-cxx23-streams.done`) and advances `650-DEV-0002` and `650-DEV-0003`, building on `agy/650-DEV-0005-posix-setjmp-and-containers` (`23480ed13`). Zero third-party crates or C/C++ files outside `ports/`.

- **CMake + Ninja cross-build toolchain & binutils wrappers (`ports/toolchain/`):**
  - `mind-ar`, `mind-ranlib`, `mind-nm`, `mind-strip` (section-header & `.mind_request`-preserving `rust-objcopy --strip-unneeded`), and `mind-pkg-config` (isolated `PKG_CONFIG_LIBDIR` under `ports/sysroot/<arch>`);
  - `ports/toolchain/cmake/x86_64-unknown-mind.cmake`, `aarch64-unknown-mind.cmake` and `mind-common.cmake` with full static-PIE `CMAKE_TRY_COMPILE_TARGET_TYPE EXECUTABLE` linking against `libmind_posix.a` via `rust-lld` and `mind_add_executable(...)` post-link `check_elf.py` verification.
- **UTF-8 / UTF-16 / UTF-32 wide-char & extended POSIX probes (`ports/posix/`):**
  - `<wchar.h>`, `<wctype.h>`, `<uchar.h>`, `<cwchar>`, `<cwctype>`, `<cuchar>` (`mbrtowc`/`wcrtomb`/`mbsrtowcs`/`wcsrtombs` streaming across 1-byte chunks and rejecting overlong/surrogate/`> U+10FFFF` with `EILSEQ`, `mbrtoc16`/`c16rtomb` UTF-16 surrogate pairs, `mbrtoc32`/`c32rtomb`, wide string/memory functions, `swprintf`, `wcstol*`/`wcstod`, `isw*`/`towlower`/`towupper`);
  - `<sys/utsname.h>` (`uname` reporting `"MIND"` + arch), C-variadic `open`/`openat`/`fcntl` (`FD_CLOEXEC`, `F_GETLK`/`F_SETLK`), `fdatasync`, `ftruncate`, `isatty`, `access`, `umask`/`chmod`/`fchmod`, and `_SC_NPROCESSORS_ONLN` from `BootInfo.cpu_count`.
- **Self-contained C++23 `<system_error>`, `<ratio>`, `<chrono>`, streams & `<filesystem>` (`ports/posix/include/c++/`):**
  - `<system_error>`, `<ratio>`, `<chrono>` (`steady_clock` / `system_clock`), `<ios>`/`<iostream>`/`<sstream>`/`<fstream>`, and `-fno-exceptions`-safe `<filesystem>` (`path`, `exists`, `file_size`, `create_directories`, `remove_all`, `canonical`, `directory_iterator`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` & `tests/posix_host.rs`: PASS (including full `cmake -G Ninja` multi-library configure + `CheckSymbolExists`/`CheckFunctionExists` positive & negative link probes + `mind-strip` + `check_elf.py` on `x86_64` and `aarch64`);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 -B tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites posix` and `--arch aarch64`: **BOTH PASS** (`psmoke`, `cxx23`, `mixffi`, `rstd`, and CMake-built `cmkguest`, zero faults, exact kernel heap reclamation).
