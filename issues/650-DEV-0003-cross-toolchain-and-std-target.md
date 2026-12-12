# 650-DEV-0003 — Static C/C++ cross toolchain and Rust `std` target (`ports/toolchain/`) for `x86_64-unknown-mind` and `aarch64-unknown-mind`

**Type:** cross toolchain and target specs (`ports/toolchain/`) · **Owner:** `DEV` (`agy/650-DEV-0002-posix-core`) · **Priority:** P2 · **Status:** in progress (2026-12-11; Phase A freestanding C11/C++23 wrappers + hard-float target specs + ELF checker done and verified on `x86_64` and `aarch64`) · **Blocked by:** Host `clang`/LLVM runtimes (`libc++`, `libunwind`) + `Rust std::sys` PAL (Phase B); [requests-KRN.md](requests-KRN.md) for threaded `libc++` and `std::thread` · **Main task:** [650](650-building-on-the-target.md), stages 2–3; prerequisite of [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) · **Constitution:** MC-3.11, MC-9.1, MC-11.1, MC-12.1, MC-12.3

## Problem

[264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) requires a static C/C++23 cross toolchain (`clang`, `lld`, `compiler-rt`, `libunwind`, `libc++abi`, `libc++`) and a Rust `std` target for `x86_64-unknown-mind` and `aarch64-unknown-mind` so that ported programs (starting with Ladybird's `js` / `test262-runner` and later its full package) can be cross-compiled on the host into static PIE ELF binaries that MIND Core's `loader` verifies and runs, while keeping all C/C++ recipes, headers and build outputs strictly outside the OS's own directories.

## Plan

1. **Sysroot and `clang` / `lld` driver configuration (`ports/toolchain/`):**
   - Pinned LLVM/Clang version and reproducible sysroot builder script under `ports/toolchain/`, never called by `02_build.sh`.
   - Linker script and CRT startup (`crt0` in Rust from `ports/posix/`) producing static PIE ELFs (`-static-pie`, `-z max-page-size=4096`, `--no-dynamic-linker`, `PT_GNU_STACK` sized explicitly, `.mind_request` and `.mind_about` preserved) compatible with `kernel/src/elf.rs` and `loader`.
   - Sysroot layout for `x86_64-unknown-mind` and `aarch64-unknown-mind`: `ports/posix/include/` headers + `libmind_posix.a` + static `libclang_rt.builtins.a`, `libunwind.a`, `libc++abi.a` and `libc++.a` (first single-threaded `-D_LIBCPP_HAS_NO_THREADS` on Phase A of `650-DEV-0002`, then full `pthread` + `PT_TLS` once `KRN`'s thread/TLS tasks land).
2. **Rust `std` target (`x86_64-unknown-mind`, `aarch64-unknown-mind`):**
   - Target specification JSONs and `std::sys` PAL binding over `libmind_posix.a` (built via `cargo -Z build-std=core,alloc,std,panic_abort` against the pinned nightly in `rust-toolchain.toml`), enabling Rust `std` crates (including Ladybird's Rust components in LibWeb/LibJS/Compositor and `650` stage 3–4 tools) to link cleanly alongside C++23 static archives.
3. **CMake and vcpkg triplets for `LBD`:**
   - `ports/toolchain/cmake/mind-x86_64.cmake` and `mind-aarch64.cmake`, plus vcpkg triplet definitions (`x64-mind`, `arm64-mind`, static-only), ready for `LBD` once all rows of `264`'s prerequisite table are in `main`.
4. **Tree-boundary check (`264` acceptance criterion):**
   - A host check verifying that no `.c`, `.cc`, `.cpp`, `.cxx` or `.h` file exists outside `ports/` (and existing `devices/rp2-link/` microcontroller firmware), and recording any third-party runtime components (`libc++`, `libunwind`, `compiler-rt`, Apache-2.0 WITH LLVM-exception) in [THIRD_PARTY.md](../THIRD_PARTY.md) when packaged.

## Acceptance criteria

- [ ] `ports/toolchain/` builds static PIE C11 and C++23 test programs (Phase A freestanding C11 and `-fno-exceptions -fno-rtti` C++23 done and verified in QEMU on `x86_64` and `aarch64`; full `libc++`/`libunwind` exceptions, RTTI, `std::vector`/`std::string`/`std::filesystem`, and after `KRN` threads+TLS `thread_local`/`std::thread`/`std::mutex` remain) for both `x86_64-unknown-mind` and `aarch64-unknown-mind`, and they pass in QEMU (`x86_64` and `aarch64`).
- [ ] `cargo -Z build-std` builds a Rust `std` test binary (`std::fs`, `std::net`, `std::time`, `std::collections`, and after `KRN` threads+TLS: `std::thread`, `std::sync`) for both targets, and it passes in QEMU (`x86_64` and `aarch64`).
- [x] Zero C/C++ files exist in OS directories outside `ports/` (and `devices/rp2-link/`, `nrl/reference/`, `tools/a733_firmware/`), enforced automatically by `tests/ports_boundary_host.rs`, and `02_build.sh` remains pure Rust.

## Progress (2026-12-11)

- **Phase A cross-toolchain wrappers & target specs implemented in `ports/toolchain/` (outside `02_build.sh`):**
  - `ports/toolchain/targets/x86_64-unknown-mind.json` (System V AMD64 hard-float `+sse,+sse2`, static PIE) and `ports/toolchain/targets/aarch64-unknown-mind.json` (AAPCS64 hard-float `+v8a,+neon,+fp-armv8`, static PIE).
  - `ports/toolchain/build_sysroot.sh`: builds `libmind_posix.a` for `x86_64` and `aarch64` with `-Z build-std=core,alloc,compiler_builtins`.
  - `ports/toolchain/linker.ld` and `ports/toolchain/check_elf.py`: enforce 4 KiB-aligned static PIE `ET_DYN` layout with `.init_array`, `.mind_request`, `.mind_about`, symbol-free `RELATIVE`-only `.rela.dyn` (`--pack-dyn-relocs=none`), zero `DT_NEEDED`/`PT_INTERP`/`PT_TLS`, and `<= 64` sections.
  - `ports/toolchain/mind-cc` and `ports/toolchain/mind-cxx`: cross-compile C11 and freestanding C++23 programs (`$MIND_CC`/`clang` when installed, falling back seamlessly to `gcc`/`g++` on `x86_64` and `aarch64-linux-gnu-gcc`/`g++` on `aarch64`) and link via `rust-lld -flavor gnu`. Note: `clang` is not yet installed on this Linux build host; installing `clang` + LLVM runtimes source enables building `libc++` / `libc++abi` / `libunwind` in Phase B.
  - Verified by `tests/ports_boundary_host.rs`, `tests/posix_host.rs` (cross-compiling and validating ELFs for both `x86_64` and `aarch64`), and `tests/qemu_smoke.py --suites posix` on both `x86_64` and `aarch64` QEMU (`MC-12.1`).
  - Extended by [650-DEV-0004](../issues-done/650-DEV-0004-cxx23-containers-and-mixed-rust-ffi.done), [650-DEV-0005](../issues-done/650-DEV-0005-setjmp-associative-stl-and-posix-helpers.done), [650-DEV-0006](../issues-done/650-DEV-0006-cmake-cross-toolchain-wchar-and-cxx23-streams.done), [650-DEV-0007](../issues-done/650-DEV-0007-sysroot-zlib-and-cmake-package-discovery.done), and [650-DEV-0009](../issues-done/650-DEV-0009-sysroot-libpng-and-sqlite.done) with CMake + Ninja cross-toolchain files (`ports/toolchain/cmake/{x86_64,aarch64}-unknown-mind.cmake`, `mind-ar`/`ranlib`/`nm`/`strip`/`pkg-config`), isolated multi-package sysroot staging (`ports/target/sysroot/<arch>` with first-party `libz.a` `ZLIB::ZLIB`, `libpng16.a` `PNG::PNG`, and `libsqlite3.a` `SQLite::SQLite3`), `<wchar.h>`/`<wctype.h>`/`<uchar.h>`, self-contained C++23 STL headers (`<vector>`, `<string>`, `<string_view>`, `<span>`, `<array>`, `<deque>`, `<queue>`, `<stack>`, `<map>`, `<set>`, `<unordered_map>`, `<unordered_set>`, `<tuple>`, `<bit>`, `<charconv>`, `<system_error>`, `<chrono>`, `<iostream>`, `<sstream>`, `<fstream>`, `<filesystem>`, `<memory>`, `<optional>`, `<variant>`, `<algorithm>`, `<functional>`), `<setjmp.h>`/`<signal.h>`/`<getopt.h>`/`<fnmatch.h>`/`<dlfcn.h>`, `ports/rust-std/` (`mind_std` Rust `std`-surface PAL over `libmind_posix.a`), and `ports/toolchain/mind-cargo` (mixed C++23 + Rust `staticlib` FFI and standalone `mind_std` ELF linking over one shared heap), verified in QEMU on both `x86_64` and `aarch64`.
- **Remaining:** LLVM `libc++` + `libunwind` (`-fexceptions` / `-frtti`), upstream `rust-src` `target_os = "mind"` `std` overlay once `PT_TLS` + threads land, CMake/vcpkg triplets, and multi-threaded runtime after `KRN` lands its prerequisites.

## Related

[650](650-building-on-the-target.md), [650-DEV-0002](650-DEV-0002-rust-posix-layer-core.md), [650-DEV-0004](../issues-done/650-DEV-0004-cxx23-containers-and-mixed-rust-ffi.done), [650-DEV-0005](../issues-done/650-DEV-0005-setjmp-associative-stl-and-posix-helpers.done), [650-DEV-0006](../issues-done/650-DEV-0006-cmake-cross-toolchain-wchar-and-cxx23-streams.done), [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [750-UPD-0019](750-UPD-0019-signed-application-packages.md), [requests-KRN.md](requests-KRN.md), [requests-NET.md](requests-NET.md), [requests-UPD.md](requests-UPD.md).
