# Ported Software Runtime and Cross-Toolchain (`ports/`)

**Status:** Stage 3 of [650](../../issues/650-building-on-the-target.md) complete in QEMU (`x86_64` and `aarch64`, ABI 54..57) via [650-DEV-0002](../../issues-done/650-DEV-0002-rust-posix-layer-core.done), [650-DEV-0003](../../issues-done/650-DEV-0003-cross-toolchain-and-std-target.done), [650-DEV-0018](../../issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done), and [650-DEV-0020](../../issues-done/650-DEV-0020-dwarf-cxx-exceptions-rtti-and-vcpkg-triplets.done).

## Strict Boundary (`MC-12.1`, `MC-12.3`)

- **OS directories remain 100% pure Rust:** zero `.c`, `.cc`, `.cpp`, `.cxx`, `.h`, or `.hpp` files exist in `kernel/`, `bootloader/`, `common/`, `libmind/`, drivers, services, or native applications, and `02_build.sh` / `scripts/build_aarch64.sh` never invoke `ports/` (enforced automatically by `tests/ports_boundary_host.rs`).
- **Capabilities are explicit, never ambient (`MC-3.1`, `MC-3.4`, `MC-3.11`):** ported binaries carry a 40-byte `PT_NOTE` `.mind_request` (`MINDREQ2`) declaring memory quotas and capability requests, operate strictly within granted VFS/network/TLS slots, and spawn package-listed helpers exclusively through `<sys/mind_helper.h>` (`loader.wit` `begin-helper`), while `fork`, `vfork`, `execve`, and ambient `posix_spawn` return `ENOSYS`.

## Components

1. **`ports/posix/` (`libmind_posix.a`):**
   - First-party `#![no_std]` + `alloc` Rust C11, POSIX, and Itanium C++23 ABI Level-II runtime over `libmind`.
   - Native ELF `PT_TLS` (`x86_64` Variant II `FS.base`, `aarch64` Variant I `TPIDR_EL0`), preemptive `pthread_*` & futex synchronization, hardware 4 KiB CoW `MAP_PRIVATE` file `mmap`, `CAP_KIND_MEMORY` `shm_open`, `SCM_RIGHTS` FD passing, W^X `mprotect` (`SYSCALL_MEM_PROTECT`), `<sys/mind_helper.h>`, self-contained C11/POSIX headers (`ports/posix/include/`), and C++23 STL + `<exception>` / `<stdexcept>` / `<typeinfo>` headers (`ports/posix/include/c++/`).
   - Itanium C++ ABI Level-II `.gcc_except_table` LSDA v1 personality (`__gxx_personality_v0`), `PT_TLS` `__cxa_eh_globals`, `std::uncaught_exceptions()`, `std::exception_ptr`, all `__cxxabiv1::*` & fundamental RTTI descriptors, and ISO C++23 `__dynamic_cast` (`src/cxx_rt.rs`).
2. **`ports/libunwind/` (`libunwind.a`):**
   - First-party `#![no_std]` Rust two-phase Itanium Level-I DWARF CFI stack unwinder (`.eh_frame_hdr` O(log N) binary search + `.eh_frame` CIE/FDE/CFI interpreter on `x86_64` and `aarch64`, including `DW_CFA_GNU_args_size` and AArch64 callee-saved VFP `d8..d15`) and `<libunwind.h>` local cursor walker.
3. **`ports/toolchain/`:**
   - Cross compilers (`mind-cc`, `mind-cxx`, per-arch `mind-{cc,cxx}-{x86_64,aarch64}`), Rust FFI & `-Z build-std=core,alloc,std,panic_abort` driver (`mind-cargo`, `prepare_rust_std.py`, `targets/{x86_64,aarch64}-unknown-mind{,-std}.json`), static-PIE linker script (`linker.ld`), and loader-invariant verifier (`check_elf.py`).
   - CMake toolchains (`cmake/{x86_64,aarch64}-unknown-mind.cmake`, `MIND_CXX_EXCEPTIONS` / `MIND_CXX_RTTI` options), static-only vcpkg triplets (`vcpkg/triplets/{x64-mind,arm64-mind}.cmake`), and 19-package `#![no_std]` Rust sysroot builder (`build_sysroot.sh`). See [`ports/toolchain/README.md`](../../ports/toolchain/README.md) for full CLI usage.
