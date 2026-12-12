# MIND Core Ports Cross-Toolchain (`ports/toolchain/`)

This directory implements Phase A of `650-DEV-0003`, `650-DEV-0004`, `650-DEV-0005`, `650-DEV-0006`, and `650-DEV-0007` (Stages 2–3 of issue `650`) under the boundary rules of issue `264`:

- **Kept outside the OS build:** `02_build.sh` and `scripts/build_aarch64.sh` remain pure Rust and never invoke `ports/`. Zero `.c`/`.cc`/`.cpp`/`.h`/`.hpp` files enter any OS directory (`tests/ports_boundary_host.rs`), and nothing of Ladybird enters the repository before `264`'s prerequisite table is complete in `main`.
- **Targets:** `targets/x86_64-unknown-mind.json` (System V AMD64 hard-float with `+sse,+sse2`, static PIE) and `targets/aarch64-unknown-mind.json` (AAPCS64 hard-float with `+v8a,+neon,+fp-armv8`, static PIE).
- **Sysroot & Runtime (`ports/posix/`, `ports/zlib/`, & `ports/rust-std/`):**
  - `build_sysroot.sh` compiles `libmind_posix.a` (`ports/posix/`) and `libz.a` (`ports/zlib/`, first-party `#![no_std]` + `alloc` Rust implementation of the zlib 1.3.1 C ABI: streaming `inflate`/`deflate` across raw/zlib/gzip/auto wrappers, `Z_SYNC_FLUSH`, custom `zalloc`/`zfree`, `compress2`/`uncompress2`, `adler32_combine`/`crc32_combine`, and `gzFile` over POSIX FDs) with `-Z build-std=core,alloc,compiler_builtins`, and stages `libmind_posix.a`, `libz.a`, `<zlib.h>`, `<zconf.h>`, `lib/pkgconfig/zlib.pc`, and `bin/pkg-config` into `ports/target/sysroot/<arch>/` (ignored under `**/target/`).
  - `ports/posix/include/` provides 41 freestanding C11/POSIX headers (`<mind/request.h>`, `<wchar.h>`, `<wctype.h>`, `<uchar.h>`, `<sys/utsname.h>`, `<setjmp.h>`, `<signal.h>`, `<getopt.h>`, `<fnmatch.h>`, `<dlfcn.h>`, `<locale.h>`, `<sys/mman.h>`, `<sys/socket.h>`, `<poll.h>`, `<pthread.h>`, etc.) and `ports/posix/include/c++/` provides self-contained, host-independent C++23 STL headers (`<type_traits>`, `<concepts>`, `<initializer_list>`, `<limits>`, `<utility>`, `<iterator>`, `<memory>`, `<bit>`, `<tuple>`, `<system_error>`, `<charconv>`, `<ratio>`, `<chrono>`, `<array>`, `<span>`, `<string_view>`, `<string>`, `<vector>`, `<deque>`, `<queue>`, `<stack>`, `<map>`, `<set>`, `<unordered_map>`, `<unordered_set>`, `<optional>`, `<variant>`, `<functional>`, `<algorithm>`, `<numeric>`, `<ios>`, `<ostream>`, `<istream>`, `<iostream>`, `<sstream>`, `<fstream>`, `<filesystem>`, `<cwchar>`, `<cwctype>`, `<cuchar>`, `<csetjmp>`, `<csignal>`, `<ctime>`) with zero host glibc or GPLv3 `libstdc++` leakage.
  - `ports/rust-std/` (`mind_std`) provides a `#![no_std]` + `alloc` Rust `std`-surface PAL (`io`, `fs`, `net`, `time`, `env`, `path`, `sync`, `thread`, `collections` including SipHash-1-3 `HashMap`/`HashSet`, `process`, `ffi`, `println!`) directly over `libmind_posix.a`'s C/POSIX FFI.

## Compiler & Linker Wrappers

- `mind-cc [--arch x86_64|aarch64] ... -o prog.elf` — compiles freestanding/POSIX C11 (`-nostdinc -isystem ports/posix/include -fPIE -fno-plt -fvisibility=hidden`) and links a static PIE ELF via `rust-lld -flavor gnu` + `linker.ld`, then validates the binary with `check_elf.py`.
- `mind-cxx [--arch x86_64|aarch64] ... [librust_guest.a ...] -o prog.elf` — compiles freestanding C++23 (`-std=gnu++23 -nostdinc -nostdinc++ -fno-exceptions -fno-rtti`, matching ported C++23 codebases that disable exceptions) against `ports/posix/include/c++` and `ports/posix/include`, links C++23 TUs + optional Rust `staticlib` archives + `libmind_posix.a`, and validates the output ELF with `check_elf.py`.
- `mind-cargo <staticlib|elf> [--arch x86_64|aarch64] --manifest-path path/to/Cargo.toml -o <libfoo.a|prog.elf>`:
  - `staticlib`: builds a Rust `staticlib` crate (using `mind_std`) for `<arch>-unknown-mind` and weakens duplicate Rust allocator/panic/mem intrinsics (`__rust_alloc*`, `rust_begin_unwind`, `memcpy`, etc.) via `rust-objcopy` so any number of Rust `staticlib` crates link into a C++23 executable alongside `libmind_posix.a` with zero duplicate symbols and **one shared heap**.
  - `elf`: links a standalone `mind_std` Rust crate (`mind_std::request!`, `mind_std::about!`, `mind_std::main!`) against `libmind_posix.a` into a verified MIND Core static-PIE ELF.
- `mind-ar`, `mind-ranlib`, `mind-nm`, `mind-strip`, `mind-pkg-config` — cross static-archive, symbol, strip (preserving `.mind_request` and ELF section headers), and isolated sysroot `pkg-config` wrappers.
- `cmake/x86_64-unknown-mind.cmake` & `cmake/aarch64-unknown-mind.cmake` (`cmake -G Ninja -DCMAKE_TOOLCHAIN_FILE=...`) — CMake + Ninja cross-compilation toolchains with full static-PIE `try_compile` link probing against `libmind_posix.a`, isolated sysroot `CMAKE_FIND_ROOT_PATH` / `CMAKE_PREFIX_PATH` / `PKG_CONFIG_EXECUTABLE` (`find_package(ZLIB REQUIRED)` and `pkg_check_modules(... zlib)` resolve strictly inside `ports/target/sysroot/<arch>/` with zero host `/usr/lib` leakage), and `mind_add_executable` / `mind_verify_elf` post-link `check_elf.py` checks (`650-DEV-0006`, `650-DEV-0007`).

Both C/C++ wrappers prefer `$MIND_CC`/`$MIND_CXX` or host `clang`/`clang++` (`--target=<arch>-unknown-none-elf`) when installed, and fall back automatically to `gcc`/`g++` (`x86_64`) and `aarch64-linux-gnu-gcc`/`aarch64-linux-gnu-g++` (`aarch64`).

## Evaluation of Upstream `cargo -Z build-std=std` (`nightly-2026-10-02`)

Inspecting `$(rustc --print sysroot)/lib/rustlib/src/rust/library/` shows two reasons unpatched upstream `-Z build-std=std` cannot target `"os": "none"` / `"os": "mind"` directly today:

1. `library/std/src/sys/alloc/mod.rs` has no `_ =>` fallback arm outside `target_family = "unix"`, `windows`, and a fixed list of OS names (`hermit`, `motor`, `solid_asp3`, `uefi`, `vexos`, `wasi`, `wasm`, `xous`, `zkvm`).
2. Setting `"target-family": ["unix"]` pulls in vendored `library/vendor/libc-0.2.189/src/unix/mod.rs`, which enumerates known `target_os` modules (`linux_like`, `bsd`, `redox`, `solarish`, `newlib`, etc.). Spoofing another OS's `target_os` would silently couple struct layouts (`struct stat`, `O_CREAT`, raw `SYS_futex` syscalls) against `MC-12.3`.

Notably, `library/std/src/sys/thread_local/mod.rs` **already** supports `"has-thread-local": false` on `target_family = "unix"` by routing `thread_local!` over `pthread_key_create` / `pthread_getspecific` / `pthread_setspecific` (already implemented in `libmind_posix.a`). Accordingly:
- **Today (ABI 46, Phase A):** `ports/rust-std/` (`mind_std`) + `ports/toolchain/mind-cargo` give ported Rust `staticlib` and binary crates a clean, zero-spoofing `std` surface over `libmind_posix.a` on both `x86_64` and `aarch64`.
- **Phase B (once `KRN` lands `PT_TLS` and shared-address-space threads + `futex`):** adding a small `target_os = "mind"` module to vendored `libc` + `std::sys::pal::unix` enables full `cargo -Z build-std=core,alloc,std,panic_abort` with `std::thread` and `#[thread_local]`.

## Readiness Matrix for `650` Stages 2–3 & `264` Prerequisites (`MC-12.3`)

| Requirement | Status on ABI 46 (`DEV`) | Remaining Prerequisite / Owner |
|---|---|---|
| ELF images up to `512 MiB` (`IMAGE_MAX`), stacks up to `8 MiB`, `.mind_request` memory quotas | **Ready & verified** (`262-KRN-0292` step 1) | `262-KRN-0292` step 2 (shared RO code pages, larger block ceiling) — `KRN` |
| Static PIE C11, CMake + Ninja cross-builds + isolated sysroot `find_package(ZLIB)` / `mind-pkg-config` (`ports/zlib/` `libz.a`), `<wchar.h>`/`<uchar.h>`, `<setjmp.h>`, & `-fno-exceptions -fno-rtti` C++23 STL (sequence/associative/hash containers, `<tuple>`, `<bit>`, `<charconv>`, `<chrono>`, `<iostream>`/`<sstream>`/`<fstream>`, `<filesystem>`) on `x86_64` & `aarch64` | **Ready & QEMU-verified** (`650-DEV-0002..0007`) | Host `clang` + LLVM `libc++`/`libunwind` for `-fexceptions`/`-frtti` & vcpkg triplets — `DEV` Phase B |
| Mixed C++23 + Rust `staticlib` FFI link over one shared POSIX heap & fd/socket table | **Ready & QEMU-verified** (`mind-cargo staticlib` + `mind-cxx`, `650-DEV-0004`) | Upstream `rust-src` `target_os = "mind"` `std` overlay — `DEV` Phase B |
| Scoped VFS files/dirs, 4 MiB arena `mmap(MAP_ANONYMOUS)`, hardware `PROT_READ` file `mmap`, pipes, clocks, `getrandom`, TCP/UDP sockets, `poll`/`select` | **Ready & QEMU-verified** (`ports/posix/`, `650-DEV-0002`) | Private COW file `mmap`, `PROT_NONE` + `mprotect` — `KRN` (`requests-KRN.md`) |
| `PT_TLS` (`thread_local` / `__thread`) and `pthread_create` + `futex` in one address space | Honest `ENOSYS` / no `PT_TLS` (`MC-12.3`) | `KRN` (`requests-KRN.md`) |
| Package-scoped helper spawning (`posix_spawn` + capability-passing `socketpair`), browsing network grant, ~330 MB application packages | Honest `ENOSYS` (`MC-12.3`) | `KRN`, `NET`, `UPD` (`requests-KRN.md`, `requests-NET.md`, `requests-UPD.md`) |
