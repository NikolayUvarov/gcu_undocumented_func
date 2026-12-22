# Rattle: Anthropic's verified Rust-like language, tried on linkproto's COBS and CRC-32C

What Rattle is, how to install it on a LEG9-class host, what it proved about our code, and why it cannot yet be used in MIND Core. Task: [800-LNK-0062](../issues-done/800-LNK-0062-rattle-probe-on-linkprotos-cobs-and-crc.done). Revision date: 2026-12-21.

## Sources

- `github.com/anthropics/rattle`, commit `3237c1496bb7566637d2bacf51c67d8c984d4e56` (pushed 2026-12-17), Apache-2.0. Read: `README.md`, `rattle/README.md`, `rattle/docs/GUIDE.md`, `rattle/tests/dialect/README.md`, `rattle/tests/runner/README.md`, `rattle/compiler/backend/abi/ffi/README.md`, `skills/rattle/SKILL.md`. Nothing from it is in this repository; `tools/rattle/setup.sh` fetches it into `~/rattle-toolchain`.
- Runs on LEG9 (WSL2 Ubuntu 24.04, 24 CPUs, 47 GiB, AVX2, no AVX-512), 2026-12-21. Logs in `~/rattle-toolchain/logs/`.

## What it is (from its README, not tested here unless said)

- A research preview, "not maintained and not accepting contributions", not security audited; its README asks not to use it in production.
- Rust's syntax, type system, MIR and standard library, plus dependent types. Contracts (`requires`, `ensures`, `#[total]`, `#[never_panics]`) are AnTT propositions; proofs are AnTT terms and tactics in `proofs/`.
- MIR has formal semantics; proof obligations are generated over MIR, and verified backends carry them to the x86-64 executable. The front end (source to MIR) is trusted. The `rattle` executable itself is not verified (it links AnTT and musl). Proofs end at a model of x86 and Linux whose match with the real ones is tested, not proved.
- Operators are proof obligations, not run-time checks: overflow, division by zero, shifts, indexing, casts that may not fit. Types are linear unless `Drop` or `Copy`. Panics abort (no unwinding).
- A Rust dialect (`.rs` files or `#![dialect(Rust)]`): overflow and bad indices panic, no contracts; Rattle proves such code free of undefined behaviour only.

## Installing (verified 2026-12-21)

`tools/rattle/setup.sh` checks the requirements, installs Bazelisk v1.31.0 (SHA-256 checked) as `~/rattle-toolchain/bin/bazel`, clones Rattle at the pinned commit and runs its `bootstrap.sh`, then proves and runs Rattle's own `//tests/programs/cat` as a smoke test.

- Requirements by its README: x86-64 Linux with AVX2, 32 GiB for the bootstrap, Bash 4.4+, coreutils 8.31+, gcc, rustup (AnTT pins `nightly-2026-08-15`), Bazel 9.3.1 through Bazelisk, network access.
- The bootstrap took **122 minutes** on LEG9's 24 CPUs (README: 4-6 h on 12). Stages 4 and 5 matched byte for byte; `build/rattle` SHA-256 `f33002fbf311d44a0c1d4df229dbcbed5bdb06e401a992fb12f615fdc35747e0`.
- Disk: `~/rattle-toolchain` 8.4 GB after the bootstrap; Bazel's cache under `~/.cache/bazel` grew to 18 GB in all (shared with other Bazel users on the host).
- The first build of any crate checks Rattle's logic and standard library (about 5 minutes here); later builds are cached.

## What it proved about our code (verified 2026-12-21)

`tools/rattle/check.sh` builds `tools/rattle/linkproto/` (its own Bazel module; `rattle-src` links to the toolchain):

| Crate | What it is | Result |
|---|---|---|
| `dialect` | `linkproto/src/cobs.rs` and `crc.rs` **unchanged** (the script refuses copies that differ), plus 4 known-answer tests | builds and is proved free of undefined behaviour with no edits and no proof written; tests 4/4 pass |
| `proved` | the same algorithms in plain Rattle, `#![total]` | proved: `encode`, `decode`, `update`, `crc32c`, `max_encoded` never panic and terminate; every index and arithmetic step is in range for **any** input; `encode` and `decode` keep `out`'s length and return a length within `out`; **`encode`'s output holds no zero byte** (the property the line framing depends on) |
| `proved_kat` | the dialect's tests against `proved` | 4/4 pass |

- The known answers were first checked against Rust's `linkproto` with `cargo test` (4/4), so both Rattle crates agree with the Rust code on them. This is evidence on these inputs, not a proof of equivalence (MC-12.2).
- **The contracts are not vacuous:** a build with `encode` writing a zero data byte was refused (`goal loop-i-preserved`), and one with `decode`'s `n > out.len() - o` check removed was refused (`goal loop-k-init`).
- The proofs needed only loop invariants and measures (`proved/proofs/Invariants.antt`) and a default tactic; no lemma by hand.
- Differences of `proved` from `linkproto`: index loops instead of `?` on `get_mut` and `copy_from_slice`; early `None` where `linkproto` would fail at its next write (same results); CRC table entries computed per byte instead of a 256-entry `const` table (8 times the work, same values).

Not proved (left open): `decode(encode(x)) == x`, and CRC-32C against a bitwise specification. Both are ordinary inductive proofs in AnTT and the next step if this work continues.

## Why it does not fit MIND Core today (verified 2026-12-21)

- **One target only:** `x86_64-linux`, user space. All 259 `#![targets(..)]` in its tree name it; its README lists a freestanding target, hardware models and other architectures as open questions. MIND Core needs x86_64 and aarch64 without Linux.
- **Its output is a static-pie Linux ELF** making Linux system calls (`readelf` of `linkproto_rs_test_harness`). MIND Core has no Linux system-call layer, so such a binary cannot run on it.
- **No proof survives being called from Rust:** a program that foreign code calls into needs `proved = False`, and a verdict refuses `extern "C" fn` exports (`ffi/README.md`, "With a verdict"). So a proved Rattle module cannot be linked into our Rust crates with its guarantee.
- The other direction works: a Rattle program can call Rust (`extern "Rust"`, `rust_deps`), with the Rust side's contract taken as an axiom.

## How it can serve us now

As a **host-side reference**: a proved model of a small, self-contained part of a protocol, kept next to the Rust code, with the same tests run on both (as `proved_kat` does), and, later, a Rattle test harness calling the Rust crate through `extern "Rust"` to compare them on generated inputs. Candidates beyond COBS and CRC: `linkproto`'s frame parsing, the NPU's weight encoder (`178-DRV-0154`). Nothing here is a guarantee for MIND Core's binaries (MC-12.1).
