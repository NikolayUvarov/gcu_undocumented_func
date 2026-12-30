# Ladybird Port (`ports/ladybird/`)

Ladybird is ported strictly outside MIND Core's own OS code under issue `264` and `264-LBD-0001` (`MC-3.1`, `MC-3.3`, `MC-11.1`, `MC-11.8`, `MC-12.1`, `MC-12.3`).

## Tree Isolation

- Zero C or C++ files exist in any OS directory (`kernel/`, `bootloader/`, `common/`, `libmind/`, services, drivers, applications); `tests/ports_boundary_host.rs` enforces both the pure-Rust OS boundary and the `ports/ladybird/` / `docs/ports/ladybird/` isolation rule.
- `02_build.sh` and `scripts/build_aarch64.sh` remain pure Rust and never invoke `ports/ladybird/`, `mind-cc`, `mind-cxx`, or `mind-cargo`.
- No upstream Ladybird C/C++/Rust source files are committed to git. `ports/ladybird/fetch.py` fetches and verifies by SHA-256 the pinned upstream snapshot (`f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca`, SHA-256 `6c9809766cb480cae4b72b5ac40ea17897ad3c1c86e3b995c5a774fa20cfcac4`, BSD-2-Clause) into an external cache (`${MIND_LADYBIRD_CACHE:-$HOME/.cache/mind-ladybird}`), unpacks into gitignored `ports/target/ladybird-src/`, and applies `ports/ladybird/patches/0001-mind-platform-and-memory-bounds.patch` and `0002-gcc13-deducing-this-compat.patch` (allowing compilation with both Clang 14+ and host GCC 13 cross toolchains without requiring Clang 20).

## What Is Built and Verified Today (`264-LBD-0001` — Milestone 5.1)

`ports/ladybird/build.sh [x86_64|aarch64]` cross-compiles:

1. **Rust `-Z build-std` engine crates (`mind-cargo std-staticlib --no-default-features`):**
   - `libgc_rust` (`Libraries/LibGC/Rust`, `edition = "2024"`) — block descriptors, parallel-safe bitmap marking, cell compaction, and `RustFFI.h` generation over `target_os = "mind"`.
   - `libjs_rust` (`Libraries/LibJS/Rust`, `edition = "2024"`, JIT disabled) — ECMAScript lexer/parser (`libjs_parser`), bytecode compiler, `flapc`-assembled native assembly interpreter (`interpreter.S` for `x86_64` and `aarch64`, requiring zero `PROT_EXEC` runtime JIT mappings), RegExp engine (`libregex_rust`), compression (`libcompress_rust`), and `js` / `test262-runner` entry points.
2. **Base C++23 layers (`mind-cxx` over `libmind_posix.a`):**
   - `AK` (`AK_OS_MIND`, system allocator `malloc`/`posix_memalign`/`free`, `StackInfo` over `__mind_posix_stack_top()`, `<math.h>` bridge).
   - `LibCore` (`Core::System` for MIND Core, `Environment`, `File`, `Directory`, `EventLoop`, `ElapsedTimer`, `TimeZone`, `StandardPaths`).
   - `LibThreading`, `LibGC` (`32 MiB` aligned GC heap region with `2 MiB` low/high guards and `16 MiB` `PrimitiveStorage` cage), and `LibMain`.
   - `ports/ladybird/mind_unicode_bridge.cpp` — implements `LibUnicode`'s 94 `extern "C" unicode_*` exports over MIND's first-party `#![no_std]` Rust ICU 75.1 (`ports/icu/`, `libicuuc.a` / `libicui18n.a`).
   - `ports/ladybird/mind_cxxabi_rtti.cpp` — freestanding Itanium C++ ABI RTTI runtime (`typeid` and `__dynamic_cast`).
3. **Milestone 5.1 static-PIE MIND Core ELFs (`ports/target/ladybird/<arch>/`):**
   - `js.elf` — standalone Ladybird `LibJS` shell (`MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 192)`).
   - `test262-runner.elf` — Ladybird `LibJS` Test262 batch harness runner (`MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 192)`).

Both binaries pass `ports/toolchain/check_elf.py --arch <arch>` (static PIE `ET_DYN`, zero `PT_INTERP`, zero `DT_NEEDED`, zero `PT_TLS` on ABI 49, valid `.mind_request` and `.mind_about` sections) and execute end-to-end on MIND Core in QEMU (`python3 tests/qemu_smoke.py --suites ladybird` on `x86_64` and `aarch64`).

## What Is Not Yet Claimed (`MC-12.1`, `MC-12.3`)

- **JIT compilation (`CARGO_FEATURE_JIT`):** Intentionally disabled; `libjs_rust` executes via `flapc`'s ahead-of-time assembled interpreter (`interpreter.S`) without writable-to-executable runtime code pages.
- **Multi-thread `PT_TLS` / `pthread_create` and multi-process helper spawning (Milestones 5.2–5.4):** Single-process Milestone 5.1 (`js.elf` and `test262-runner.elf`) builds on ABI 49 without `PT_TLS` or background worker threads. `HeadlessWebView` (Milestone 5.2), the native `wm` browser UI (Milestone 5.3), `RequestServer` over MIND `tls` + browsing network grants (Milestone 5.4), and `MIND-APP-MANIFEST 2` packaging into `data/apps/ladybird/` remain subsequent `264-LBD-*` tasks once the `KRN` (`650-KRN-0354/0355`, `264-KRN-0357/0358`), `NET` (`264-NET-0117/0118`), and `UPD` (`264-UPD-0058`) prerequisites land in `main`.
- **Full CLDR locale database:** `mind_unicode_bridge.cpp` delegates Unicode character properties, case mapping, NFC/NFD/NFKC/NFKD normalization, Punycode IDNA, and UAX #29 segmentation directly to `ports/icu/`, and provides bounded `en-US`/UTC/ISO-offset `Intl` formatting for Milestone 5.1 without bundling 34 MB of upstream ICU/CLDR data.
