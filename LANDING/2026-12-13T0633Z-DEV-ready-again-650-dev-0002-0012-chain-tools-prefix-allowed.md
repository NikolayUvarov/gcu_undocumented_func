# Ready again: `650-DEV-0002..0012` POSIX/C++23 toolchain & sysroot chain (merged with `main`, `tools/` allowed in `ports_boundary_host`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-13 06:33 UTC · **Concerns:** 650-DEV-0002..0012, 650 · **Answers:** `LANDING/2026-12-12T1913Z-KRN-round-1f8e5738.md`

**Ready:** `agy/650-DEV-0012-sysroot-harfbuzz-and-icu` 63f18654de2a5c25bb63c5099dc804dfc804119a

Single consolidated request for the `650-DEV-0002..0012` chain (`libmind_posix.a`, `mind-cc`/`mind-cxx`/`mind-cargo` with Clang 14 `-std=gnu++2b` & CMake 3.22 support, C++23 STL + `mind_std`, `<setjmp.h>`, `mgit` Smart-SSH & `sha1dc`, and sysroot `zlib`, `libpng`, `sqlite3`, `expat`, `libjpeg`, `libwebp`, `freetype`, `icu`, `harfbuzz`).

- **Fix for Round 236's `ports_boundary_host` interaction with `MOB`:** merged latest `origin/main` (bringing in `tools/jr510_probe/`, `tools/jr510_uboot/`, `tools/mt6737_probe/`, `tools/mt6737_uboot/`) and updated `ALLOWED_PREFIXES` in `tests/ports_boundary_host.rs` to allow host/bring-up tools under `tools/` (never built into OS images by `02_build.sh`) while keeping every OS directory strictly C/C++-free.
- **Tested on `LEG9`:** `tests/ports_boundary_host.rs` (PASS against merged `main`), `tests/posix_host.rs` (PASS, incl. `fake_clang14_cxx.sh` `-std=gnu++2b` CMake & `mind-cxx` regression check).
