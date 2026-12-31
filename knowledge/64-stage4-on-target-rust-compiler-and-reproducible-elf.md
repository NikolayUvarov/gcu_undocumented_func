# 64 — Stage 4 on-target Rust compilation: three toolchain paths evaluated, and byte-for-byte reproducible static-PIE ELF64 generation in `mrc` (`650-DEV-0022`)

**Date:** 2026-12-30 · **Scope:** MIND Core `x86_64` and `aarch64` (`ABI_VERSION = 57`, `common/abi.rs`; `mrc/`, `tools/mrc/`, `ports/posix/`, `ports/toolchain/`); host `LEG9` (Ubuntu 24.04 under WSL2, 24 logical x86-64 CPUs, QEMU 8.2.2 TCG, OVMF/AAVMF 2024.02, pinned `rust-toolchain.toml` `nightly-2026-10-02` / `rustc 1.101.0-nightly (c36f14571 2026-10-01)` / LLVM 23.1.1) (`MC-9.1`, `MC-12.1`, `MC-12.2`, `MC-12.3`).

---

## 1. Engineering evaluation of Stage 4's three paths on MIND Core

Stage 4 of [650 — Building on the target](../issues/650-building-on-the-target.md) asks for an evaluation of three approaches to compiling Rust natively on MIND Core — `rustc + LLVM + lld`, `rustc + rustc_codegen_cranelift`, and Redox/relibc's self-hosting precedent alongside cross-built minimal tools — and sets the first acceptance milestone:

> *"First goal and acceptance: `libmind` and one program built on the target, cross-built tools first. The program runs, and its image is compared with the host's build."*

### 1.1 Platform constraints measured on MIND Core (`ABI_VERSION = 57`)

| Resource | MIND Core limit on `main` (`2026-12-30`) | Source in tree |
|---|---|---|
| Per-application private memory ceiling (`MINDREQ2` `memory_mib`) | `APP_MEMORY_MAX = 1024` MiB (`1 GiB`) | `common/abi.rs` (`APP_MEMORY_MAX`) |
| Loaded ELF image ceiling (`IMAGE_MAX`) | `512` MiB | `common/abi.rs` ([262-KRN-0292](../issues/262-KRN-0292-programs-larger-than-8-mib.md)) |
| Boot volume (`FAT16`) | `504` MiB (`usb_root/` / `aarch64_root/`); separate persistent data partition ([211](../issues/211-intel-pc-from-a-sata-ssd.md)) is not yet mounted as a writable POSIX `/usr` tree | [650](../issues/650-building-on-the-target.md) |
| POSIX runtime (`ports/posix/`, `libmind_posix.a`) | Native ELF `PT_TLS`, preemptive `pthread` + futex, CoW `MAP_PRIVATE` file `mmap`, `shm_open`, `SCM_RIGHTS`, W^X `mprotect`, and package-scoped `<sys/mind_helper.h>` helpers (`begin-helper`), **without** unconstrained Unix `fork()`/`execve(path)` over arbitrary filesystem binaries or dynamic `dlopen()` (`static-PIE` only) | [650-DEV-0018](../issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done), [650-DEV-0020](../issues-done/650-DEV-0020-dwarf-cxx-exceptions-rtti-and-vcpkg-triplets.done) |

### 1.2 Comparison of the three toolchain paths

1. **Path A — Full upstream `rustc` + LLVM 23.1.1 + `ld.lld` (MIT OR Apache-2.0):**
   - **Measured footprint on `LEG9` (`du -sh "$(rustc --print sysroot)"`):** the `minimal` profile sysroot of `nightly-2026-10-02-x86_64-unknown-linux-gnu` occupies **1.5 GiB** on disk (`libLLVM.so` + `librustc_driver.so` + target `rlib`s + `rust-lld`), three times the 504 MiB FAT16 boot volume.
   - **Runtime dependencies:** upstream `rustc` loads proc-macro and codegen backends via `dlopen` unless linked into a monolithic static-PIE driver; LLVM + `rustc_middle` routinely exceed `1.0–2.5 GiB` RSS on medium crates (above `APP_MEMORY_MAX = 1024 MiB`); and `cargo` coordinates multi-crate builds via `posix_spawn`/`fork`+`exec` jobserver pipes across `rustc` and `rust-lld` child processes.
   - **Status (`MC-12.3`):** **not running on MIND Core today**. Requires (a) raising or badging toolchain memory quotas above `1024 MiB` (`KRN`), (b) a multi-gigabyte writable data partition ([211](../issues/211-intel-pc-from-a-sata-ssd.md) / [307](../issues/307-the-stores-own-partition.md)) holding the Rust sysroot and vendored crates, (c) a monolithic static-PIE `rustc` build (`llvm-libunwind`, static `librustc_driver`, built-in `lld`), and (d) general child-process `posix_spawn` + pipe jobserver wiring in `ports/posix/`.

2. **Path B — Upstream `rustc` front-end + `rustc_codegen_cranelift` (`cg_clif`, Apache-2.0 WITH LLVM-exception):**
   - **What it removes:** replaces C++ LLVM (`~80–110 MiB` stripped code + multi-hundred-MiB optimization passes) with a pure-Rust code generator (`cranelift-codegen` + `object`), cutting backend binary size and compile latency significantly.
   - **What remains unchanged:** still runs the full upstream `rustc` front-end (`rustc_parse`, `rustc_resolve`, `rustc_hir`, `rustc_middle`, `rustc_borrowck`, `rustc_mir_build`), still needs a complete precompiled `core`/`alloc`/`std` `.rlib` sysroot (`> 250 MiB`) on persistent storage, still requires an ELF linker (`ld.lld` or `wild`/`object` static-PIE linker) for final executable linking, and under default `cg_clif` loads the codegen backend as a shared library unless patched into `rustc_interface`'s static backend table.
   - **Assessment:** `cg_clif` is the right intermediate step *after* persistent multi-gigabyte storage and `posix_spawn` child-process execution exist on target, because it eliminates cross-compiling C++ LLVM onto `libmind_posix.a`, while still needing the same front-end RAM, sysroot storage, and process model as Path A.

3. **Path C — Precedent from Redox OS (`relibc`) vs MIND Core, and `mrc` (`650-DEV-0022`):**
   - **What Redox OS needed to run `rustc` + `cargo` on target** (studied from upstream Redox OS `rust` and `relibc` repositories, MIT):
     1. A Unix-style `fork()`/`execve()` + `pipe()` + `waitpid()` process model in `relibc` with global path resolution (`/bin/rustc`, `/bin/cc`, `/usr/lib/...`), whereas MIND Core intentionally forbids ambient filesystem execution authority (`MC-3.1`, `MC-3.8`) and grants helper launches explicitly through `loader`.
     2. Multi-gigabyte RedoxFS disk images holding the pre-built `rustc`/`cargo`/`llvm`/`lld` tree and crate registry cache.
     3. Multi-gigabyte guest RAM (`>= 4 GiB` recommended in Redox's self-hosting build instructions).
   - **Stage 4 first-milestone path (`mrc` + `tools/mrc`, implemented in `650-DEV-0022`):** a self-contained, `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` deterministic Rust-subset native compiler and static-PIE ELF64 + `PT_NOTE` `MINDREQ2` linker (`7,416` lines in `mrc/src/*.rs` + `493`-line `mrc/libmind_core/libmind.rs`), shared identically between `mrc.elf` on MIND Core (`623,672` B on `x86_64`, `557,472` B on `aarch64`, running in a `64` MiB `MINDREQ2` quota with `SLOT_NETWORK` empty) and `tools/mrc` on the host.
   - **Why this cleanly satisfies Stage 4's first milestone without weakening `MC-12.3`:** `mrc` compiles an actual `#![no_std]` `libmind` core source file (`libmind.rs`) and multi-file Rust application sources (`app.rs`, `math.rs`) 100% offline inside MIND Core into native `x86_64` and `aarch64` static-PIE ELF64 executables, runs the target-built `.elf` live through MIND Core's unmodified `shell` and `loader`, and matches the host `tools/mrc` output **byte-for-byte (`0`-byte diff, `MC-9.1`)**, while documenting honestly that full upstream `rustc + cargo` remains open for the subsequent Stage 4–5 steps.

---

## 2. Deterministic static-PIE ELF64 architecture of `mrc`

### 2.1 Zero-relocation PC-relative static PIE and strict `W^X` (`MC-3.3`)

MIND Core's kernel ELF loader (`kernel/src/elf.rs` and `libmind/src/elf_requests.rs`) requires:
- `ET_DYN` (`e_type = 3`) position-independent 64-bit little-endian ELF (`EM_X86_64 = 62` or `EM_AARCH64 = 183`);
- at least one `PT_LOAD` segment, every `PT_LOAD` `p_align >= 4096` with `p_vaddr % 4096 == p_offset % 4096`, no writable+executable segment (`W^X`, `MC-3.3`), and no two `PT_LOAD` segments overlapping in the same 4 KiB page;
- a 40-byte `PT_NOTE` (`name = "MIND\0"`, `n_type = 2` `MINDREQ2`, `desc = [flags, memory_mib, more, stack_bytes, 0]`, refusing `n_type = 1` `MINDREQ1` by name per `MC-12.4`).

`mrc/src/elf.rs` lays out every output image deterministically across three page-separated `PT_LOAD` segments with zero `R_*_RELATIVE` dynamic fixups needed at startup:

| Virtual / file page | Program headers | Permissions | Contents |
|---|---|---|---|
| `0x0000 .. align4k(ro_end)` | `PT_LOAD` + `PT_NOTE` + `PT_PHDR` | `PF_R` (`R--`) | 64-byte ELF64 header, 6 `Phdr` entries (`336` B), 40-byte `.mind_request` (`MINDREQ2`), `.mind_about` UTF-8 text, deduplicated `.rodata` pool |
| `ro_end .. align4k(text_end)` | `PT_LOAD` | `PF_R \| PF_X` (`R-X`) | `_start` entry stub saving `(BootInfo*, SyscallMailbox*)` (`(rdi, rsi)` on `x86_64`, `(x0, x1)` on `aarch64`), `mind::sys::check_abi()` (`ABI_VERSION == 57`, `MC-11.1`), compiled functions, runtime division-by-zero / slice-bounds panic trap |
| `text_end .. text_end + 0x1000` | `PT_LOAD` | `PF_R \| PF_W` (`RW-`) | `p_filesz = 0, p_memsz = 64` (`.bss` globals `__MRC_BOOT_INFO`, `__MRC_MAILBOX`, scratch state) |
| — | `PT_GNU_STACK` | `PF_R \| PF_W` (`RW-`) | `p_memsz = stack_bytes` (default `262,144` B = `256` KiB, non-executable) |

All cross-segment references use pure PC-relative addressing (`lea reg, [rip + disp32]` on `x86_64`; `adrp reg, target_page` + `add reg, reg, #page_off` on `aarch64`), and all internal hash tables in `mrc` use ordered `BTreeMap`s with zero embedded host paths or timestamps, making compilation a pure mathematical function `(arch, sources) -> Vec<u8>` (`MC-9.1`).

### 2.2 Cortex-A53 erratum 843419 avoidance in `mrc/src/aarch64.rs` (`000-KRN-0454`)

Per [51 — The Cortex-A53 erratum 843419](51-cortex-a53-erratum-843419.md) and [000-KRN-0454](../issues-done/000-KRN-0454-the-cortex-a53-erratum-843419.done), an `ADRP` instruction placed at page offset `0xFF8` or `0xFFC` on affected Cortex-A53 revisions (such as the Allwinner H5 and H618 boards) can compute a corrupted base address when followed by a load/store pair. Because `mrc` links `aarch64` binaries directly without calling `ld.lld --fix-cortex-a53-843419`, `mrc/src/aarch64.rs` checks `(text_vaddr + current_offset) & 0xFFF` before emitting every `ADRP` and inserts `nop` (`0xD503_201F`) whenever the `ADRP` would land at `0xFF8` or `0xFFC`. Both `tests/mrc_host.rs` (on a `> 12 KiB` multi-page `.text` image) and `tests/qemu_smoke.py --suites mrc` run `scripts/check_a53.py` on `mrc`'s `aarch64` output (`0` sequences found).

---

## 3. Verified byte-for-byte host vs on-target QEMU measurements (`MC-9.1`, `MC-12.1`)

Configuration: `LEG9` (`Ubuntu 24.04.3 LTS` on WSL2, QEMU `8.2.2`, 4 virtual CPUs, `-nic none` air-gapped guest, `rtc="utc"`, `ABI_VERSION = 57`), compiling `libmind.rs` (`15,885` B, SHA-256 `bf226d80f6f61e03d9c3b2c92a5505cffec9bd5e796b93c4935750ca8b440e2e`) + `data/stage4/app.rs` + `data/stage4/math.rs`:

| Artifact | Target ISA | Byte size | Host `tools/mrc` SHA-256 | On-target `mrc.elf` SHA-256 (4-CPU QEMU `-nic none`) | Byte diff |
|---|---|---:|---|---|---:|
| `libmind.rs` (`dump-libmind`) | source | `15,885` | `bf226d80f6f61e03d9c3b2c92a5505cffec9bd5e796b93c4935750ca8b440e2e` | `bf226d80f6f61e03d9c3b2c92a5505cffec9bd5e796b93c4935750ca8b440e2e` | `0` B |
| `app.elf` (`libmind.rs + app.rs + math.rs`) | `x86_64` | `41,464` | `6763e277b1cb9e183373917d5a13c85d1db569dbc54caf06329d8fc5baa65702` | `6763e277b1cb9e183373917d5a13c85d1db569dbc54caf06329d8fc5baa65702` | `0` B |
| `app.elf` (`libmind.rs + app.rs + math.rs`) | `aarch64` | `45,560` | `b2b4e39e10ddb4bcba59feb6787683975a5fd80f2dd1e9c266d4795a1a234ecb` | `b2b4e39e10ddb4bcba59feb6787683975a5fd80f2dd1e9c266d4795a1a234ecb` | `0` B |

Live execution of the target-compiled `ram:out/app.elf` inside MIND Core (`run ram:out/app.elf stage4-live`) verified `BootInfo.abi_version == 57`, CLI argument passing (`ARG=stage4-live`), cross-module recursion (`FIB12=144`), `&mut` struct mutation (`ACC=1337`), signed 64-bit division (`SQUOT=-19`), `mind:vfs@2` file read (`ram:in.txt`, `24` B) and file write (`ram:out.txt`, `STAGE4-VFS-OK:24:144\n`, `21` B) with `CAP_REVOKE` (`MC-2.6`), `SYSCALL_UPTIME`, exit code `0`, and `0` kernel faults.

---

## 4. Negative results and pitfalls recorded

1. **Diverging `return` bodies vs block tail-expression type coercion (`mrc/src/sema.rs`):**
   - **Tried:** Coercing every function body's `Block.tail` (`Option<Expr>`, defaulting to `Ty::Unit` when absent) directly to the function's declared return type.
   - **Observed (`tests/mrc_host.rs`):** Functions written in explicit `return expr;` style (`tail == None`) failed semantic analysis with `type mismatch: expected u64, found ()`, and `Stmt::If` / `Stmt::While` scopes popped their local `BTreeMap` before checking block tail expressions.
   - **Fix:** Added explicit divergence tracking (`expr_diverges` / `stmt_diverges` over `return` and `loop` without `break`) so diverging statement sequences satisfy non-unit return signatures, and unified `Stmt::If`, `Stmt::While`, and `Stmt::Loop` onto `check_block_expr` so block-scoped bindings stay visible to tail expressions.
2. **Shell `write <path> <text>` trailing newline in VFS test fixtures (`tests/qemu_smoke.py`):**
   - **Tried:** Seeding `ram:in.txt` via `write ram:in.txt mind-stage4-vfs-payload` and asserting `vfs::read_file` returned `23` bytes.
   - **Observed (`x86_64` 4-CPU QEMU):** Target-compiled `app.elf` exited with `92` (`BAD_VFS_READ=24`) because MIND Core's shell `write` command appends `\n` (`24` bytes total).
   - **Fix:** Updated the fixture expectation to `24` bytes including the trailing `\n` (`b"mind-stage4-vfs-payload\n"`).
