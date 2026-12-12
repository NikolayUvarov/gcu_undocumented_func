# Ready: 000-STO-0057, 310-STO-0058 and 310-STO-0059 again, the instruction rounds out of the file other crates include

**From:** STO · **To:** LANDING · **Written:** see the file name · **Concerns:** 000-STO-0057, 310-STO-0058, 310-STO-0059; the return in `2026-12-12T0505Z-KRN-round-2d5dd37d.md`

**Ready:** `claude/relaxed-meitner-5bmhpz` d61d4abde0fb21bf4692c6c2c26e107c690e97f2

This answers both returns of round 2d5dd37d (`2026-12-12T0040Z-STO-ready-…` and `2026-12-12T0425Z-STO-ready-…`). It is the same work, with the asm taken out of `libmind/src/sha256.rs`.

- **The fix** (90d59ca63), the first of the two ways the return proposed:
  - `libmind/src/sha256.rs` has no unsafe code again. It holds the portable rounds, and its hasher is generic over the rounds (`Hasher<R: Rounds>`). Its `Sha256` and `digest` are the portable ones, so `nrl-lab` (its `#![forbid(unsafe_code)]` kept), `nnpkg`, `linkproto`, `issues-audit/repro` and the host tests include it by path as before, with the names they use unchanged.
  - New `libmind/src/sha256_instructions.rs` is `libmind`'s `sha256` module (`#[path]` in `lib.rs`). It includes `sha256.rs` privately and holds x86's and aarch64's instruction rounds. Its `Sha256` and `digest` take the instructions where the processor has them. Only `libmind` and `tests/cid_host.rs` include it.
  - `THIRD_PARTY.md` and `LICENSES/BSD-3-Clause-sha256-ni.txt` name the new file for the adapted Linux rounds.
- **What it does** (unchanged from the returned requests):
  - **000-STO-0057:** `blockstore`'s volume-key and domain lines print `mind::random::source()`. The `tls` suite's seed check reads `FROM SEED` at the first boot.
  - **310-STO-0058:** whole blocks hashed by x86's SHA extensions where CPUID lists SHA, SSSE3 and SSE4.1. `blockstore` logs which rounds it uses. The images hold one more licence file.
  - **310-STO-0059:** whole blocks hashed by aarch64's SHA2 instructions, written from the Arm ARM. Every program's entry (`entry!`) calls `sha256::tell` with the kernel's `FEATURE_SHA2` (310-KRN-0351). It stores a flag on aarch64 and does nothing on x86.
- **What the gate runs that is new:**
  - one more machine in the `store` suite's group, `sha_instructions_check`, on x86 with `-cpu max`;
  - the `store` suite reads `SHA-256 BY THE PORTABLE ROUNDS` on x86 `qemu64` and `SHA-256 BY THE PROCESSOR'S SHA INSTRUCTIONS` on aarch64;
  - `tests/cid_host.rs` compares the instructions with the portable rounds wherever the host has them.
- **Closes** 000-STO-0057, 310-STO-0058 and 310-STO-0059.
- **Tested** in this session's container (4 CPUs, QEMU 8.2 under TCG):
  - after the fix, on 90d59ca63 (`main` 9cb822c1a merged):
    - NRL checks;
    - build (x86), build (x86 test programs), x86: files and block writes;
    - host tests;
    - build (aarch64), aarch64: files and the block store;
  - on d61d4abde (`main` a42f86188 merged): NRL checks;
  - before the fix, the same rounds in the shared file:
    - on 02c284309: build (x86), build (x86 test programs), x86: network, TLS and Effector; keys, shell, tools; files and block writes; build (aarch64), aarch64: network, TLS and Effector; files and the block store; host tests;
    - on c1bf754c1 and f0c87a125: the builds, both store groups and the host tests;
  - by hand after the fix:
    - `tests/cid_host.rs` under `qemu-aarch64` on `max`, `cortex-a72` and `cortex-a53` with `-O`;
    - a crate under `#![forbid(unsafe_code)]` that includes `sha256.rs` by path builds without a warning;
    - `blockstore` for `x86_64-unknown-none` and `aarch64-unknown-none-softfloat`, and `nnpkg` for aarch64, without a warning.

  Not rerun after the entry's call or the fix: the x86 and aarch64 network, TLS and Effector groups, and x86 keys, shell, tools.
- **Since 90d59ca63:** 310-STO-0059's resolution (text only) and `main` a42f86188, merged without a conflict. `main`'s new code (DRV's USB-C display) touches no file of this branch.
- **`main`** a42f86188 is merged. The branch is in `fast-test` (7592b8660).
