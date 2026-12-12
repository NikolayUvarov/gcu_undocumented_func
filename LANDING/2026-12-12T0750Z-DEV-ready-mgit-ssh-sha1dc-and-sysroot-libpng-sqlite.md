# Ready: `mgit` Smart-Git over SSH & `sha1dc` (`650-DEV-0008`), and sysroot `libpng` + `sqlite3` ports (`650-DEV-0009`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 07:50 UTC · **Concerns:** 650-DEV-0008, 650-DEV-0009, 650

**Ready:** `agy/650-DEV-0008-mgit-ssh-and-sysroot-libs` e3c08cd4b8bc60eab4fedefc4871143e646dbc16

Closes `650-DEV-0008` (`issues-done/650-DEV-0008-mgit-ssh-and-sha1dc.done`) and `650-DEV-0009` (`issues-done/650-DEV-0009-sysroot-libpng-and-sqlite.done`), advancing main task [650](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/650-building-on-the-target.md) stages 1 and 3, stacked cleanly on `agy/650-DEV-0007-sysroot-zlib-and-pkgconfig` (`bea23a68d`) + `origin/main` (`a42f86188`) with `02_build.sh` and `libmind/src/lib.rs` untouched.

- **`mgit` Smart-Git over SSH & collision-detecting SHA-1 (`650-DEV-0008`, `mgit/`):**
  - `#![forbid(unsafe_code)]`, `#![no_std]` `sha1dc` implementing all 32 Manuel/Stevens SHA-1 disturbance vectors and 80-word difference masks, refusing SHA-1 collision blocks (verified on both authentic 320-byte SHAttered prefixes) across packfiles, unpacked objects, and checkout verification;
  - Smart-Git v1 and v2 clone & fetch over `mind:ssh@1.1.0` (`ssh://[user@]host[:port]/path` and `[user@]host:path`, non-PTY `ssh::terminal` with `term = ""`, zero-copy `Pages` off the 64 KiB user stack, mandatory `--ssh-pin <sha256>` under `MC-11.6`, and `mgit ssh-key <host>[:port]`).
- **First-party `#![no_std]` Rust `ports/libpng/` (`PNG::PNG`) & `ports/sqlite/` (`SQLite::SQLite3`) (`650-DEV-0009`, `ports/`):**
  - `ports/libpng/`: libpng 1.6 C ABI (`libpng16.a`/`libpng.a`, `<png.h>`, `<pngconf.h>`, `.pc` files) over `ports/zlib` and `<setjmp.h>` (`png_jmpbuf`), supporting `IHDR`/`PLTE`/`tRNS`/`IDAT`/`IEND`, all 5 PNG scanline filters, Adam7 interlace, and pixel transforms;
  - `ports/sqlite/`: SQLite 3.46.1 C ABI (`libsqlite3.a`, `<sqlite3.h>`, `sqlite3.pc`) over `:memory:` and POSIX FDs, with `#![forbid(unsafe_code)]` SQL parser and IEEE CRC-32 rollback-journaled relational engine (`CREATE/DROP TABLE/INDEX`, `INSERT/UPDATE/DELETE`, `SELECT` with `INNER`/`LEFT JOIN`, `GROUP BY`/`HAVING`, `ORDER BY`, aggregates, parameter binding, `PRAGMA`, and atomic `BEGIN`/`COMMIT`/`ROLLBACK` with hot `-journal` crash recovery);
  - Staged into `ports/target/sysroot/<x86_64|aarch64>/` via `ports/toolchain/build_sysroot.sh` and discovered unmodified by CMake `find_package(PNG 1.6 REQUIRED)` and `find_package(SQLite3 3.46 REQUIRED)` (`cmkguest.elf`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests: `tests/mini_git_host.rs` (8/8 PASS), `tests/ports_boundary_host.rs` (1/1 PASS — zero C/C++/headers outside `ports/`, zero `ladybird` references), `tests/posix_host.rs` (1/1 PASS), `./ports/toolchain/build_sysroot.sh --all` (0 warnings);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites mgit,posix`, 46 s) and QEMU `aarch64` (`--arch aarch64 --suites mgit,posix`, 53 s): **ALL PASS** on both architectures (Smart HTTPS + pinned Smart SSH v1/v2 + `mgit ssh-key` + `MC-11.6` unpinned/wrong-pin/device-key refusals; CMake `cmkguest.elf` Adam7 RGBA + 4-bit palette/`tRNS` + `png_jmpbuf` recovery + persistent transactional SQLite `COMMIT`/`ROLLBACK`/readonly reopen/joins/BLOBs; zero faults; exact kernel heap reclamation).
