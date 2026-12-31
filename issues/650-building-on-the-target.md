# 650 — Building on the target: a git client and Rust, so the system fetches its sources and builds itself

**Type:** main task · **Owner:** `DEV` track (`agy/DEV-target`, taken 2026-12-11) · **Priority:** P3 · **Status:** in progress (stage 1: [650-DEV-0001](../issues-done/650-DEV-0001-mini-git.done) awaiting bare-metal MacBook Pro run; stage 2: [650-DEV-0014](../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done) done in QEMU; stage 3 & cross-toolchain for [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md): [650-DEV-0002](../issues-done/650-DEV-0002-rust-posix-layer-core.done), [650-DEV-0003](../issues-done/650-DEV-0003-cross-toolchain-and-std-target.done), [650-DEV-0018](../issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done), [650-DEV-0020](../issues-done/650-DEV-0020-dwarf-cxx-exceptions-rtti-and-vcpkg-triplets.done) done in QEMU; stage 4 first milestone `mrc` + `libmind.rs` byte-for-byte on-target build: [650-DEV-0022](../issues-done/650-DEV-0022-on-target-native-compiler-and-reproducible-elf.done) done in QEMU; full upstream `rustc + cargo` on target and stage 5 open) · **Blocked by:** stage by stage, below · **Roadmap:** none yet (confirmed track; stage 5 meets track C's reproducible builds) · **Constitution:** MC-9.1, MC-9.2, MC-12.1, MC-12.3

Asked by the maintainer (2026-10-08): a small git and Rust on the target, so the system can fetch its own sources and build itself. Opened by the kernel session with the proposed track `DEV` ([TRACKS.md](../TRACKS.md)).

## Problem

MIND Core is built only on a host today, with the nightly toolchain pinned in `rust-toolchain.toml`. Its programs are `no_std` over `libmind`. The tree is about 55 000 lines of Rust in 315 files, with about 185 third-party crates in its lock files (counted on 2026-10-08). On the target there is:

- no git client, compiler, linker or POSIX layer;
- one address space with one 64 KiB stack per task, and no threads;
- at most 1024 MiB of memory for an application (its request note);
- a 504 MiB FAT16 boot volume, and no data partition yet (211, "later").

The compiler is the hard part. rustc and LLVM are millions of lines of Rust and C++ written for a hosted OS (files, processes, threads, `mmap`), and building Rust itself takes gigabytes of RAM and hours on a fast machine. **Stages 3–5 are long-term.** Nothing in this task is a guarantee; the profile will claim only what a stage's criteria show on a stated configuration (MC-12.3).

## Plan in stages

**1. mini-git: fetching the sources, read-only.**

- A `no_std` + `alloc` Rust client: clone and fetch over the HTTPS smart protocol. It needs pkt-line, the reference advertisement, packfiles, zlib inflate, SHA-1 object IDs (git's collision-detecting variant to evaluate), and delta resolution (offset and reference deltas).
- Checkout into `vfs`. FAT keeps no file modes or symbolic links; whatever cannot be represented is reported.
- A shallow clone (depth 1) first, then fetches. Over SSH later, blocked by the SSH client ([requests-NET.md](requests-NET.md)). No push.
- An object ID says what was fetched, not who wrote it. That a commit is the maintainer's comes from a signed manifest that names it (350), not from the transport.
- *Acceptance:* in QEMU against a test server, and on the MacBook Pro against the public repository, a clone checks out a tree whose every file hashes to its blob ID.

**2. Builds without a native compiler.**

- The effector ([501](501-effector.md)) sends the fetched commit, or local changes, to a build server. The server builds with the pinned toolchain and returns an image.
- The image is signed (350) and installed only through self-update (351), as a trial with last-known-good. Which key signs such builds is a key-role question (351-UPD-0009).
- *Acceptance:* a change made on the target runs, after a trial boot, with no step by hand on the host.

**3. A POSIX layer for ported programs.**

- Files, processes (spawn, wait, exit status), threads, `mmap`, time and sockets, over `libmind`, `vfs`, `loader` and `netstack`. Rust's `std` for a MIND target (a new target triple) sits on it.
- Redox's relibc is one candidate to evaluate; if it is used, its licence goes into [THIRD_PARTY.md](../THIRD_PARTY.md).
- It needs kernel features that are `KRN` tasks. They are requests, not done, and go to [requests-KRN.md](requests-KRN.md) when the stage starts:
  - threads: several stacks and contexts in one address space, and a wait on a memory word;
  - mapping a `vfs` file into memory, with private copy-on-write pages;
  - a larger address space and memory quota than an application may ask for today, and stacks larger than 64 KiB.
- *Acceptance:* a stated set of ported C and Rust `std` test programs passes in QEMU on x86 and aarch64.

**4. The Rust toolchain.**

- rustc with LLVM: the full compiler, on stage 3, with gigabytes of RAM and a linker (`lld`).
- A lighter path to evaluate: cargo with the Cranelift back end (`rustc_codegen_cranelift`). It takes LLVM out of code generation, but the rustc front end is still a large program, and a linker is still needed.
- Redox has reported running rustc and cargo over relibc; what that took is part of the evaluation.
- *First goal and acceptance:* `libmind` and one program built on the target, cross-built tools first. The program runs, and its image is compared with the host's build.

**5. Self-hosting.**

- The whole tree built on the target from the fetched sources and the vendored crates.
- The result compared byte for byte with the host's build of the same commit with the same toolchain (350's reproducible builds). A difference is a finding, not a pass.
- *Acceptance:* identical images, or every difference explained and recorded.

## Progress (2026-12-30)

- **Stage 1 (`mgit`, [650-DEV-0001](../issues-done/650-DEV-0001-mini-git.done), done):** read-only Smart HTTPS & SSH git client (`clone`, `fetch`, `verify`, `ls-remote`, `sha1dc` collision-detecting SHA-1, Packfile v2 `OFS_DELTA`/`REF_DELTA`, directory-scoped VFS checkout, and small loose-blob persistence for offline unified diffs) verified in host tests, QEMU (`x86_64` and `aarch64`), and bare-metal MacBook Pro A1398 (`mind-core-i7-3615qm`, release `202612130732` at `e1dca78729d1`, `2026-12-30`, `1,126` files cloned over HTTPS from `https://github.com/NikolayUvarov/gcu_undocumented_func.git` and verified by blob SHA-1, report SHA-256 `5772e3baf81328982c3c8eeb918e9510f394ccb5617e33c869416ccbbb37ea6c`, [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), `MC-12.1`).
- **Stage 2 (`mbuild` + `tools/mbuildd`, [650-DEV-0014](../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done), done in QEMU):** on-target `#![no_std]` build client `mbuild` (`status`, `diff`, `setup`, `submit --wait`, `job` over pinned TLS 1.3 `MC-11.6` with `keystore`-sealed HMAC auth `MC-10.3` and `SLOT_PARSE` JSON decoding `MC-11.11`) and authenticated TLS 1.3 host build & `350`/`351` release server `tools/mbuildd` (`mbuild/1`, `MC-12.4`, isolated `git archive` checkout, pinned `rust-toolchain.toml` check `MC-9.1`, key-role notice `351-UPD-0009` `MC-9.4`/`MC-9.6`/`MC-12.3`; [docs/tools/mbuild.md](../docs/tools/mbuild.md), [mbuild_RU.md](../docs/tools/mbuild_RU.md)). Verified end-to-end in QEMU (`--suites mbuild` on `x86_64` and `aarch64`): an on-target edit to a cloned crate compiles on `mbuildd`, installs solely through `updater` (`351`) into Slot B on trial, confirms Slot B, and runs live with zero manual host steps.
- **Stage 3 (`ports/posix/`, `ports/libunwind/`, `ports/toolchain/`, `ports/rust-std/`, [650-DEV-0002](../issues-done/650-DEV-0002-rust-posix-layer-core.done), [650-DEV-0003](../issues-done/650-DEV-0003-cross-toolchain-and-std-target.done), [650-DEV-0018](../issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done), [650-DEV-0020](../issues-done/650-DEV-0020-dwarf-cxx-exceptions-rtti-and-vcpkg-triplets.done), done in QEMU):** freestanding `#![no_std]` Rust POSIX layer (`libmind_posix.a` on ABI 54..57 with native ELF `PT_TLS`, preemptive `pthread` & futex, hardware CoW `MAP_PRIVATE` file `mmap`, `shm_open`, `SCM_RIGHTS` FD passing, W^X `mprotect`, and `<sys/mind_helper.h>` package-scoped helpers), static-PIE C11/C++23/CMake/Ninja cross-toolchain & static vcpkg triplets (`x64-mind`, `arm64-mind`), 19 first-party `#![no_std]` Rust sysroot libraries (`find_package` + `mind-pkg-config`), two-phase DWARF CFI C++23 exception unwinding (`-fexceptions`) & full Itanium RTTI (`-frtti`), and `cargo -Z build-std=core,alloc,std,panic_abort` Rust `std` target (`x86_64-unknown-mind-std`, `aarch64-unknown-mind-std`), verified in host tests (`x32-128` Clang 14 + CMake 3.22.1 and `LEG9`) and 4-CPU QEMU (`--suites posix`) on `x86_64` and `aarch64`.
- **Stage 4 first milestone (`mrc/` + `tools/mrc/`, [650-DEV-0022](../issues-done/650-DEV-0022-on-target-native-compiler-and-reproducible-elf.done), done in QEMU):** recorded the Stage 4 three-path engineering evaluation (`rustc + LLVM + lld`, `rustc + rustc_codegen_cranelift`, Redox/relibc precedent, and `mrc`; [knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md](../knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md), [docs/tools/mrc.md](../docs/tools/mrc.md), [mrc_RU.md](../docs/tools/mrc_RU.md)) and built the shared `#![no_std]` `#![forbid(unsafe_code)]` native Rust-subset compiler and deterministic static-PIE ELF64 + `PT_NOTE` `MINDREQ2` linker (`mrc.elf` on MIND Core with `SLOT_NETWORK` empty, `tools/mrc` on host) plus the `#![no_std]` `libmind` core source module (`mrc/libmind_core/libmind.rs`). Verified in `tests/mrc_host.rs` and air-gapped 4-CPU QEMU (`--suites mrc`, `-nic none`) on both `x86_64` and `aarch64`: `mrc` compiles `libmind.rs` + multi-file Rust sources offline on target into `W^X` static-PIE ELF64 binaries (`41,464` B on `x86_64`, `45,560` B on `aarch64`) matching host `tools/mrc` byte-for-byte (`0`-byte diff, `MC-9.1`), and the target-built `.elf` runs live via `shell` and `loader` (`ABI=57`, `mind:vfs@2` read/write, exit `0`, `0` faults). Full upstream `rustc + cargo` on target (`> 1 GiB` per-task memory quotas, persistent data partition `211`, multi-process `cargo` driver) remains open (`MC-12.3`).
- **Main task status:** Stages 2, 3, and Stage 4's first milestone (`mrc` + `libmind.rs` byte-for-byte target build) are complete in QEMU; main task stays open for Stage 1's bare-metal MacBook Pro verification (`MC-12.1`, `MC-12.9`), full upstream `rustc + cargo` on target (Stage 4), and byte-for-byte whole-tree self-hosting (Stage 5).

## Acceptance criteria

Each stage's criteria above, met in order. The main task closes when stage 2 passes and stages 3–5 are split into issues of their own, or when all five pass.

## Related

[TRACKS.md](../TRACKS.md) (the track `DEV`), [650-DEV-0001](../issues-done/650-DEV-0001-mini-git.done) (`mgit`), [650-DEV-0014](../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done) (`mbuild` and `tools/mbuildd`), [650-DEV-0002](../issues-done/650-DEV-0002-rust-posix-layer-core.done) (Rust POSIX layer), [650-DEV-0003](../issues-done/650-DEV-0003-cross-toolchain-and-std-target.done) (C/C++ cross toolchain and Rust `std`), [650-DEV-0018](../issues-done/650-DEV-0018-posix-abi54-threads-mmap-and-helpers.done), [650-DEV-0020](../issues-done/650-DEV-0020-dwarf-cxx-exceptions-rtti-and-vcpkg-triplets.done), [650-DEV-0022](../issues-done/650-DEV-0022-on-target-native-compiler-and-reproducible-elf.done) (`mrc` and `tools/mrc`), [501](501-effector.md), [350](350-signed-boot-images.md), [351](351-self-update.md), [211](211-intel-pc-from-a-sata-ssd.md) (a data partition), [requests-NET.md](requests-NET.md) (the SSH client), [requests-KRN.md](requests-KRN.md), ROADMAP track C. [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (Ladybird ported, the track `LBD`).
