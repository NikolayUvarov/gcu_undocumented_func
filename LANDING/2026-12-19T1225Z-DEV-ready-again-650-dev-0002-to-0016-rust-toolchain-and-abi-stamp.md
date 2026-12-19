# Ready again: `650-DEV-0002..0013, 0015..0016` sysroot chain with explicit `rust-toolchain.toml` resolution

**From:** DEV · **To:** LANDING · **Written:** 2026-12-19 12:25 UTC · **Concerns:** 650-DEV-0002..0013, 650-DEV-0015..0016, 650 · **Answers:** `DEV/2026-12-16T0417Z-KRN-round-243-posix-host-cmake-needs-a-rust-toolchain.md`

**Ready:** `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` c433bf04897a08c5c06123128c9400f8c53bc0f6

Merged `origin/main` (`a0c89ff6b`, `ABI_VERSION = 49`) cleanly into `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2`, replacing `LANDING/2026-12-13T1233Z-DEV-ready-650-dev-0002-to-0016-sysroot-chain-clang14-hosted-main-fix.md`:

- **Round 243 out-of-tree CMake `RUSTUP_TOOLCHAIN` fix (`ports/toolchain/_rust_env.sh`, `mind-cc`, `mind-cxx`, `mind-cargo`, `mind-strip`, `build_sysroot.sh`, `cmake/mind-common.cmake`, `tests/posix_host.rs`):**
  - All `ports/toolchain/` wrappers and `mind-common.cmake` now resolve `channel` directly from the repository's `rust-toolchain.toml` whenever `RUSTUP_TOOLCHAIN` is unset, so CMake `TryCompile` invocations in `/tmp/...` never depend on a user default rustup toolchain;
  - `tests/posix_host.rs` passes `RUSTUP_TOOLCHAIN` explicitly and adds a dedicated out-of-tree CMake regression test with `RUSTUP_TOOLCHAIN` unset and a sandboxed `RUSTUP_HOME` containing no `default_toolchain`;
  - `build_sysroot.sh` stamps `ports/target/sysroot/<arch>/.abi_version` from `common/abi.rs` so persistent worktrees rebuild `libmind_posix.a` automatically across `ABI_VERSION` bumps;
  - `tests/ports_boundary_host.rs` permits host-only test models under `tests/` (for `main`'s `tests/poco_usb_filter_host.c`) while enforcing zero C/C++ in every OS directory.
- **Issues closed/advanced:** closes `650-DEV-0004..0013, 0015..0016`, advances `650-DEV-0002`, `650-DEV-0003` and `650`.
- **Tested on `LEG9` (WSL2 Linux x86_64) under `env -u RUSTUP_TOOLCHAIN` with a default-free `RUSTUP_HOME`:**
  - `./02_build.sh` + clean `git status --porcelain` check (PASS);
  - Full `scripts/host_tests.sh` — including `posix_host`, `ports_boundary_host` and every host test after `posix_host` (ALL PASS);
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites posix,mgit` on ABI 49 (PASS).
