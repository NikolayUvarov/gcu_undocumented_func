# Ready: `agy/264-LBD-0001-ladybird-foundation` (`650-DEV-0017` + `264-LBD-0001` Milestone 5.1)

**From:** `LBD` & `DEV` (Antigravity)
**To:** `LANDING` (`KRN` integrator)
**Date:** 2026-12-19

**Ready:** `agy/264-LBD-0001-ladybird-foundation` 64e0c7ce93a536d84bc8c73d62c73e613a5866b4

## Issues closed and advanced

- **Closes:** `650-DEV-0017` (`issues-done/650-DEV-0017-sysroot-skia-cpu-and-rust-build-std.done`) — first-party `#![no_std]` Rust CPU-only Skia 148 2D rasterizer (`ports/skia/`, `libskia.a`, `#![forbid(unsafe_code)]` `raster.rs`, C++23 Skia 148 headers, `unofficial-skiaConfig.cmake`, `skia.pc`) and `cargo -Z build-std=core,alloc,std,panic_abort` target specs & `std::sys` PAL (`ports/toolchain/prepare_rust_std.py`, `mind-cargo std-staticlib`/`std-elf`, `edition = "2024"`, `AF_UNIX` `socketpair`/`sendmsg`/`recvmsg`).
- **Closes:** `264-LBD-0001` (`issues-done/264-LBD-0001-ladybird-foundation-and-js-shell.done`) — Ladybird foundation and Milestone 5.1 (`js.elf` and `test262-runner.elf`) strictly outside MIND Core's OS directories (`ports/ladybird/`, `docs/ports/ladybird/`, zero C/C++ in OS directories enforced by `tests/ports_boundary_host.rs`, zero upstream C/C++/Rust source files committed to git; SHA-256-verified `ports/ladybird/fetch.py` for `f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca`, `AK_OS_MIND` / `target_os = "mind"` patches, 32 MiB `LibGC` region + 16 MiB `PrimitiveStorage` cage, 94-symbol `ports/icu` `LibUnicode` bridge, freestanding Itanium C++ ABI RTTI, `libgc_rust` + `libjs_rust` `flapc` ahead-of-time native `interpreter.S`).
- **Advances:** `264` (Milestone 5.1 complete on `x86_64` and `aarch64`) and `650` (`650-DEV-0003` stage 3).

## Ordering note

This branch stacks directly on `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` (`c433bf04897a08c5c06123128c9400f8c53bc0f6`, already queued in `LANDING/2026-12-19T1225Z-DEV-ready-again-650-dev-0002-to-0016-rust-toolchain-and-abi-stamp.md`) and merges `origin/main` (`eb84dcfcf`, ABI 49). Because `agy/264-LBD-0001-ladybird-foundation` is a strict superset of `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2`, it can either land right after `c433bf0489` or land both together in the same round.

## What was tested and where (LEG9, WSL2 Ubuntu 24.04)

- **Pure-Rust OS boundary & Ladybird port host checks:**
  - `tests/ports_boundary_host.rs`: passed (`os_tree_stays_pure_rust_and_ports_isolated`).
  - `tests/posix_host.rs`: passed (including under no-default-rustup-toolchain environment `env -u RUSTUP_TOOLCHAIN` in `/tmp`, CMake+Ninja `find_package(unofficial-skia)` + `mind-cargo std-elf`).
  - `tests/ladybird_port_host.rs`: passed (4/4: SHA-256 tamper refusal, patch & 94-symbol `unicode_*` inventory, `x86_64` & `aarch64` `-frtti` `dynamic_cast` ELFs, and `check_elf.py` on `x86_64` & `aarch64` `js.elf` and `test262-runner.elf`).
  - Full `scripts/host_tests.sh`: passed (all 684 CI checks, 0 failures).
- **QEMU `x86_64` (`qemu-system-x86_64`, 4 CPUs, `-cpu qemu64,+rdrand`):**
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites posix,ladybird`: **PASS** (`posix` + `ladybird`: `js /data/lbd/suite.js` ES2024 private fields/generators/BigInt, TypedArrays in 16 MiB `PrimitiveStorage` cage, Unicode NFC/NFD/RegExp, `Intl` over `ports/icu`, 12,000-node `LibGC` 32 MiB churn, `Promise` `async`/`await`, and `t262run` Test262 batch harness `DONE 3`, zero faults, 100% kernel heap reclamation).
- **QEMU `aarch64` (`qemu-system-aarch64`, 4 CPUs, `virt`):**
  - `python3 tests/qemu_smoke.py --arch aarch64 --qemu qemu-system-aarch64 --suites posix,ladybird`: **PASS** (`posix` + `ladybird` with identical ES2024, `LibGC`, `PrimitiveStorage`, `Intl`, Test262 batch harness, zero faults, and 100% kernel heap reclamation).
