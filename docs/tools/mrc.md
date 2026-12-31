# On-target native Rust-subset compiler and deterministic static-PIE ELF64 linker: `mrc` and `tools/mrc`

**Version:** 1.0 (2026-12-30) · **Track:** `DEV` ([TRACKS.md](../../TRACKS.md)), main task [650](../../issues/650-building-on-the-target.md) (stage 4 first milestone, [650-DEV-0022](../../issues-done/650-DEV-0022-on-target-native-compiler-and-reproducible-elf.done)) · **Russian:** [mrc_RU.md](mrc_RU.md)

Stage 4 of [650](../../issues/650-building-on-the-target.md) (*"4. The Rust toolchain"*) sets the first on-target native compilation milestone:

> *"First goal and acceptance: `libmind` and one program built on the target, cross-built tools first. The program runs, and its image is compared with the host's build."*

`mrc` (`mrc/` on MIND Core, `tools/mrc/` on the build host) implements this milestone as a self-contained `#![no_std]` + `alloc` (`#![forbid(unsafe_code)]`) native Rust-subset compiler and deterministic static-PIE ELF64 + `PT_NOTE` `MINDREQ2` linker targeting both `x86_64` and `aarch64`. Because `mrc.elf` on MIND Core and `tools/mrc` on the host embed the identical `#![no_std]` compiler library crate, compiling the on-target `libmind` core source module (`libmind.rs`) and a multi-file Rust program offline inside MIND Core produces **byte-for-byte identical `.elf` binaries** (`0`-byte diff, identical `SHA-256`, `MC-9.1`) to the host build.

---

## Honest scope and Stage 4 boundaries (`MC-12.1`, `MC-12.2`, `MC-12.3`)

In accordance with `MC-12.3` (never presenting a design step or subset as a broader guarantee):

- **What `mrc` delivers today (`650-DEV-0022`):**
  - **100% offline on-target native compilation (`MC-3.1`):** `mrc.elf` requests only `REQUEST_CONSOLE | REQUEST_FILES` (`memory: 64` MiB). It holds **no `SLOT_NETWORK`, `SLOT_TLS`, or `SLOT_SSH` capability** and requires no `mbuildd` server.
  - **Compiled `#![no_std]` `libmind` core source module (`mrc/libmind_core/libmind.rs`):** parses, type-checks, and compiles `mind::abi` (`ABI_VERSION = 57`), `mind::sys` (raw `SyscallMailbox` `int 0x80` / `svc #0` traps, `check_abi()` enforcing `MC-11.1`, `uptime_ms`, `clock_ns`, `sleep_ms`, `copy_args`, `stdin_read`, `exit`), `mind::console` (`SYSCALL_LOG` chunked writer + `SLOT_CONSOLE` 15-byte IPC mirror + integer/hex formatters), and `mind::vfs` (`mind:vfs@2` buffer-call `read_file` and `write_file` enforcing `CAP_REVOKE` `MC-2.6` and call-buffer zeroing before `SYSCALL_FREE`).
  - **Multi-file Rust subset:** `#![no_std]`, `#![no_main]`, inline `mod name { ... }` and multi-file `mod name;`, `use path::item;` / `use path::*;`, `mind::request!(...)`, `mind::about!(...)`, `const` expressions, value and borrowed `struct`s, fixed arrays `[T; N]`, byte and string slices (`&[u8]`, `&mut [u8]`, `&str`) with runtime bounds checks (`MRC PANIC` + exit `101`), `fn` recursion, `let` / `let mut`, `if` / `else`, `while`, `loop`, `break`, `continue`, `return`, signed and unsigned integer arithmetic (`u8`, `u16`, `u32`, `u64`, `usize`, `i32`, `i64`, `isize`) with zero-divisor guards, bitwise/shift operators, short-circuit `&&` / `||`, and `as` casts.
  - **Deterministic static-PIE ELF64 + `PT_NOTE` `MINDREQ2` output (`MC-3.3`, `MC-9.1`):** pure PC-relative machine code (`ET_DYN`, non-overlapping 4 KiB-aligned `PT_LOAD` segments with strict `W^X` `R--` / `R-X` / `RW-` permissions, non-executable 256 KiB `PT_GNU_STACK`, 40-byte `PT_NOTE` `MIND\0` `MINDREQ2`, `.mind_about` section, and automatic Cortex-A53 erratum 843419 page-tail `ADRP` avoidance on `aarch64` verified by `scripts/check_a53.py`).
- **What `mrc` is NOT (`MC-12.3`):**
  - `mrc` is **not** upstream `rustc` or `cargo`. It does not implement generics, trait resolution, borrow-checker lifetimes, closures, enums with payloads, procedural macros, or DWARF unwinding, and it compiles the standalone `libmind.rs` core module rather than the full 190-module `libmind/` crate with external crates.
  - Running full upstream `rustc` (either `rustc + LLVM + ld.lld` or `rustc + rustc_codegen_cranelift`) and `cargo` natively on MIND Core remains future Stage 4–5 work requiring `> 1 GiB` per-task memory quotas (`APP_MEMORY_MAX` is `1024 MiB` today), a multi-gigabyte persistent data partition ([211](../../issues/211-intel-pc-from-a-sata-ssd.md)) for the Rust sysroot and vendored crate cache, and a `posix_spawn`-based multi-process `cargo` driver over `ports/posix/`. The full three-path engineering evaluation is recorded in [knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md](../../knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md).

---

## Command-line usage (identical on MIND Core and host)

### 1. Check status and offline capability posture

```text
MIND> mrc
MRC: READY ABI=57 DEFAULT_ARCH=x86_64 OFFLINE=true (SLOT_NETWORK EMPTY)
MRC: COMMANDS: build, inspect, dump-libmind (mrc --help for options)
```

### 2. Extract `libmind.rs` and compile a multi-file program on MIND Core

```text
MIND> mrc dump-libmind -o ram:src/libmind.rs
MIND> edit ram:src/math.rs
MIND> edit ram:src/app.rs
MIND> mrc build --lib ram:src/libmind.rs ram:src/app.rs ram:src/math.rs -o ram:out/app.elf
MIND> mrc inspect ram:out/app.elf
MIND> sha256 < ram:out/app.elf
MIND> run ram:out/app.elf hello-stage4
```

- Omitting `--lib` uses the identical built-in `LIBMIND_CORE_SOURCE` prelude; passing `--no-prelude` compiles freestanding code without `mind::*`.
- Passing `--arch x86_64` or `--arch aarch64` selects the target ISA explicitly (both architectures can cross-compile for each other on either host or MIND Core).

### 3. Build and compare on the host (`tools/mrc`)

```bash
cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    dump-libmind -o /tmp/libmind.rs

cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    build --arch x86_64 --lib /tmp/libmind.rs app.rs math.rs -o /tmp/app-x86_64.elf

cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    build --arch aarch64 --lib /tmp/libmind.rs app.rs math.rs -o /tmp/app-aarch64.elf

sha256sum /tmp/app-x86_64.elf /tmp/app-aarch64.elf
```

Because `mrc` embeds no file paths, timestamps, pointer addresses, or randomized hash maps (`BTreeMap` only), `/tmp/app-<arch>.elf` on the host and `ram:out/app.elf` built inside MIND Core have the exact same byte count and `SHA-256` digest (`MC-9.1`).

---

## Verification (`MC-12.1`, `MC-12.2`)

- **Host unit & integration suites:**
  - `tests/mrc_host.rs`: multi-arch (`x86_64` and `aarch64`) compilation of `hello`, multi-file `libmind.rs + app.rs + math.rs`, `W^X` segment checks (`MC-3.3`), `libmind::elf_requests` `PT_NOTE` `MINDREQ2` and `.mind_about` section checks, byte-for-byte host-path vs target-VFS-path determinism (`MC-9.1`), `> 12 KiB` multi-page `aarch64` `.text` validation through `scripts/check_a53.py` (`000-KRN-0454`), and 16 malformed-source and bad-ELF (`MINDREQ1` `MC-12.4`, `W+X` `MC-3.3`) diagnostic refusals.
  - `tools/mrc/tests/cli.rs`: host CLI `dump-libmind`, `--lib` vs embedded `libmind` byte-for-byte identity across `x86_64` and `aarch64`, and `mrc inspect`.
- **QEMU end-to-end suite (`tests/qemu_smoke.py --suites mrc` on 4-CPU `x86_64` and `aarch64`):** boots air-gapped MIND Core (`-nic none`), verifies `SLOT_NETWORK EMPTY` and malformed-source refusal on the target, extracts `ram:src/libmind.rs` (`15,885` B, SHA-256 `bf226d80f6f61e03d9c3b2c92a5505cffec9bd5e796b93c4935750ca8b440e2e`), compiles `libmind.rs + app.rs + math.rs` for both native and cross architectures inside MIND Core (`x86_64`: `41,464` B, SHA-256 `6763e277b1cb9e183373917d5a13c85d1db569dbc54caf06329d8fc5baa65702`; `aarch64`: `45,560` B, SHA-256 `b2b4e39e10ddb4bcba59feb6787683975a5fd80f2dd1e9c266d4795a1a234ecb`), verifies byte-for-byte `SHA-256` equality (`0`-byte difference) against host `tools/mrc`, and runs the target-built `.elf` live through `shell` and `loader` (`ABI=57`, CLI arguments, `mind:vfs@2` file read/write, `uptime_ms`, exit `0`, zero faults).
- Tests are evidence for the tested configurations only, not a proof (`MC-12.1`, `MC-12.2`, `MC-12.9`).
