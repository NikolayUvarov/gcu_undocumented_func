# Ready: multi-package sysroot staging, first-party `ports/zlib/` (`libz.a`), and CMake `find_package(ZLIB)` / `pkg-config` discovery (`650-DEV-0007`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 02:42 UTC · **Concerns:** 650-DEV-0007, 650-DEV-0003, 650, 264

**Ready:** `agy/650-DEV-0007-sysroot-zlib-and-pkgconfig` bea23a68d792576be2e95f6c2cff5770d03b7ff8

Closes `650-DEV-0007` (`issues-done/650-DEV-0007-sysroot-zlib-and-cmake-package-discovery.done`) and advances `650-DEV-0003`, building on `agy/650-DEV-0006-cmake-wchar-and-streams` (`7660ee3e0`). First-party dual-licensed MIT/Apache-2.0 `#![no_std]` + `alloc` Rust implementation (zero external downloads, zero `THIRD_PARTY.md` changes, zero C/C++ outside `ports/`).

- **First-party memory-safe `zlib` 1.3.1 C ABI port (`ports/zlib/` -> `libz.a`, `<zlib.h>`, `<zconf.h>`, `zlib.pc`):**
  - `#![forbid(unsafe_code)]` Adler-32 / `adler32_combine`, IEEE CRC-32 / `crc32_combine`, resumable streaming `InflateCore` (raw `-15..-8`, zlib `8..15`, gzip `24..31` with `FEXTRA`/`FNAME`/`FCOMMENT`/`FHCRC`/CRC-32/`ISIZE`, auto `40..47` down to 1-byte `avail_in`/`avail_out`), and resumable streaming `DeflateCore` (level 0 stored and levels `1..=9` LZ77 + fixed/canonical dynamic Huffman, `Z_NO_FLUSH`/`Z_SYNC_FLUSH`/`Z_FULL_FLUSH`/`Z_FINISH`);
  - C ABI `z_stream` FFI honoring custom `zalloc`/`zfree`/`opaque` hooks, one-shot `compress2`/`uncompress2`, and `gzFile` (`gzopen`, `gzread`, `gzwrite`, `gzprintf`, `gzgets`, `gzseek`, `gztell`, `gzclose`) over POSIX FDs;
  - Unified multi-`staticlib` Rust `GlobalAlloc` forwarding (`__mind_posix_rust_{alloc,alloc_zeroed,dealloc,realloc}` in `libmind_posix.a`) so any number of linked Rust `staticlib` archives (`mind_std`, `libz.a`, future ports) share `libmind_posix.a`'s exact heap layout.
- **Multi-package sysroot staging & unmodified CMake / `pkg-config` discovery (`ports/toolchain/`):**
  - `build_sysroot.sh` stages `libmind_posix.a`, `libz.a`, headers and `zlib.pc` into `ports/target/sysroot/<arch>/` (ignored under `**/target/`);
  - Unmodified CMake `find_package(ZLIB 1.3 REQUIRED)` (`ZLIB::ZLIB`) and `pkg_check_modules(... REQUIRED IMPORTED_TARGET zlib>=1.3)` resolve strictly inside the MIND sysroot while blocking host `/usr`.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` & `tests/posix_host.rs`: PASS (12-way bidirectional interop against Python's C `zlib`/`gzip`, 1-byte streaming, custom `zalloc`/`zfree` zero-leak accounting, corrupt Adler-32/CRC-32 rejections, `gzFile`, and CMake `find_package(ZLIB)` + `pkg_check_modules` cross-builds passing `check_elf.py` on `x86_64` and `aarch64`);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 -B tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites posix` and `--arch aarch64`: **BOTH PASS** (all 5 guest binaries including CMake-built `cmkguest` linking `ZLIB::ZLIB`, zero faults, exact kernel heap reclamation).
