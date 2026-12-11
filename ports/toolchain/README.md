# MIND Core Ports Cross-Toolchain (`ports/toolchain/`)

This directory implements Phase A of `650-DEV-0003` (Stage 2 of issue `650`) under the boundary rules of issue `264`:

- **Kept outside the OS build:** `02_build.sh` and `scripts/build_aarch64.sh` remain pure Rust and never invoke `ports/`. Zero `.c`/`.cc`/`.cpp`/`.h`/`.hpp` files enter any OS directory (`tests/ports_boundary_host.rs`).
- **Targets:** `targets/x86_64-unknown-mind.json` (System V AMD64 hard-float with `+sse,+sse2`, static PIE) and `targets/aarch64-unknown-mind.json` (AAPCS64 hard-float with `+v8a,+neon,+fp-armv8`, static PIE).
- **Sysroot & Runtime (`ports/posix/`):** `build_sysroot.sh` compiles `libmind_posix.a` (`#![no_std]` + `alloc` Rust over `libmind`) with `-Z build-std=core,alloc,compiler_builtins`.
- **Compiler & Linker Wrappers:**
  - `mind-cc [--arch x86_64|aarch64] ... -o prog.elf` — compiles freestanding/POSIX C11 (`-nostdinc -isystem ports/posix/include -fPIE -fno-plt -fvisibility=hidden`) and links a static PIE ELF via `rust-lld -flavor gnu` + `linker.ld`, then validates the binary with `check_elf.py`.
  - `mind-cxx [--arch x86_64|aarch64] ... -o prog.elf` — compiles freestanding C++23 (`-std=gnu++23 -nostdinc -nostdinc++ -fno-exceptions -fno-rtti`) against `ports/posix/include/c++` and `ports/posix/include` (`operator new`/`delete`, `__cxa_atexit`, `__cxa_guard_*`, `.init_array` global constructors).
  - Both wrappers prefer `$MIND_CC`/`$MIND_CXX` or host `clang`/`clang++` (`--target=<arch>-unknown-none-elf`) when installed, and fall back automatically to `gcc`/`g++` (`x86_64`) and `aarch64-linux-gnu-gcc`/`aarch64-linux-gnu-g++` (`aarch64`). Note: full LLVM `libc++` + `libunwind` (`-fexceptions` / `-frtti`) requires installing `clang` + LLVM runtimes on the build host and `PT_TLS` from `KRN` (Phase B).

## Phase A Scope & Non-Claims (`MC-12.3`)

- Every binary declares its explicit capability request via `MIND_REQUEST(flags, memory_mib)` (`<mind/request.h>`), producing the 16-byte `.mind_request` note checked by `check_elf.py`.
- Single-threaded execution only: `pthread_create` and `fork` fail honestly with `ENOSYS` until `KRN` lands shared-address-space threads, `PT_TLS`, and package-scoped helper spawning (`issues/requests-KRN.md`).
