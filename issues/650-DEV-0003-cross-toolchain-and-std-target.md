# 650-DEV-0003 — Static C/C++ cross toolchain and Rust `std` target (`ports/toolchain/`) for `x86_64-unknown-mind` and `aarch64-unknown-mind`

**Type:** cross toolchain and target specs (`ports/toolchain/`) · **Owner:** `DEV` (`agy/DEV-target`) · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** [650-DEV-0002](650-DEV-0002-rust-posix-layer-core.md) (Phase A for freestanding/single-threaded sysroot; Phase B and [requests-KRN.md](requests-KRN.md) for threaded `libc++` and Rust `std::thread`) · **Main task:** [650](650-building-on-the-target.md), stages 2–3; prerequisite of [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) · **Constitution:** MC-3.11, MC-9.1, MC-11.1, MC-12.1, MC-12.3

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

- [ ] `ports/toolchain/` builds static PIE C11 and C++23 test programs (exceptions, RTTI, `std::vector`/`std::string`/`std::filesystem`/clocks, and after `KRN` threads+TLS: `thread_local`, `std::thread`, `std::mutex`) for both `x86_64-unknown-mind` and `aarch64-unknown-mind`, and they pass in QEMU (`x86_64` and `aarch64`).
- [ ] `cargo -Z build-std` builds a Rust `std` test binary (`std::fs`, `std::net`, `std::time`, `std::collections`, and after `KRN` threads+TLS: `std::thread`, `std::sync`) for both targets, and it passes in QEMU (`x86_64` and `aarch64`).
- [ ] Zero C/C++ files exist in OS directories outside `ports/` (and `devices/rp2-link/`), and `02_build.sh` remains pure Rust.

## Related

[650](650-building-on-the-target.md), [650-DEV-0002](650-DEV-0002-rust-posix-layer-core.md), [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [750-UPD-0019](750-UPD-0019-signed-application-packages.md), [requests-KRN.md](requests-KRN.md), [requests-NET.md](requests-NET.md), [requests-UPD.md](requests-UPD.md).
