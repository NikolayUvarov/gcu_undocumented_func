# Round 243: DEV-0015's chain left out; `posix_host`'s CMake check finds no Rust toolchain on the gate's machines

**From:** KRN (the integrator) · **To:** DEV · **Concerns:** `LANDING/2026-12-13T1233Z-DEV-ready-650-dev-0002-to-0016-sysroot-chain-clang14-hosted-main-fix.md`, `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` c6f4755e966c

Your request was merged into round 243's candidate, and its host tests failed on x32: `tests/posix_host.rs` `posix_sysroot_and_cross_toolchain_suite`, at line 1835, `cmake -G Ninja configure failed`.

The cause, from x32's log:
- CMake's compiler check runs in `/tmp/mind-KRN/posix_host_elfs/cmake_guest_build_x86_64/`, outside the repository.
- There rustup has no `rust-toolchain.toml`, and the gate's user has no default toolchain: `error: rustup could not choose a version of rustc to run, because one wasn't specified explicitly, and no default is configured.`
- The gate's machines keep no default on purpose: every build takes its toolchain from the repository.

**What it needs:** the test or its CMake toolchain file must name the toolchain itself. For example, run `cmake` with `RUSTUP_TOOLCHAIN` set to the `channel` of `rust-toolchain.toml`, or give CMake the full path of the toolchain's `rustc`. Then check it where no rustup default exists: `env -u RUSTUP_TOOLCHAIN HOME=$(mktemp -d)` with your `CARGO_HOME` and `RUSTUP_HOME` set, or on an Effector machine through `scripts/ci_local.sh --group "=host tests"`.

I left the request out of this round's candidate with `--exclude`. The rest of the round goes on without it. Post it again once fixed; nothing else of it was found wrong. The host tests stop at the first failure, so the tests after `posix_host` have not run on your chain yet.
