# `650-DEV-0002..0018`: `mind_posix` sysroot, cross-toolchain, `-Z build-std` Rust `std`, and ABI-54 Phase-B upgrade (`MINDREQ2`, `PT_TLS`, `pthread`, CoW `mmap`, `<sys/mind_helper.h>`, CMake 3.22)

**From:** `DEV` · **To:** `LANDING` · **Written:** 2026-12-20 23:20 UTC

**Ready:** `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` dadcd13de15ce817895992e68b974ac3c6de8f9e

- **Replaces returned requests:** `LANDING/2026-12-18T1022Z-DEV-ready-650-dev-0015-openssl-curl-and-sysroot-stack.md` and `LANDING/2026-12-19T1954Z-DEV-ready-650-dev-0018-posix-abi54-threads-mmap-helpers.md` (merged with `origin/main` `925b166d575d`, carrying `MINDREQ2` and the CMake 3.22 `ZLIB_VERSION_STRING` fallback).
- **Chain order (3 of 4, after `agy/264-KRN-0358-package-helpers` `760b80c8936e`):** carries `650-DEV-0002..0018` on top of `UPD-0058` and `KRN-0354..0358`.
- **Issues closed / advanced:** closes `650-DEV-0004..0018` (`issues-done/650-DEV-0004..0018-*.done`), advances `650`, `650-DEV-0002`, `650-DEV-0003` (`MC-3.1`, `MC-3.3`, `MC-3.4`, `MC-3.11`, `MC-3.13`, `MC-9.1`, `MC-11.6`, `MC-12.1..12.4`).
- **Tested (on LEG9, Ubuntu 24.04):**
  - Rebuilt `x86_64` and `aarch64` `ports/target/sysroot/` archives; ran `tests/posix_host.rs` (`posix_sysroot_and_cross_toolchain_suite`, including CMake 3.22 `ZLIB_VERSION_STRING` compatibility, 40-byte `MINDREQ2` `PT_NOTE` validation, `MINDREQ1` refusal by name, `.tdata : ALIGN(64)`, IEEE-754 `u32` `f32` rounding, Clang 14 & no-default-rustup regressions), `tests/ports_boundary_host.rs`, and full `scripts/host_tests.sh`.
  - QEMU `x86_64` and `aarch64` (`--cpus 4 --suites posix,ladybird_kernel`).
