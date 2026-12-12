# Ready: 000-STO-0057 (the random source named), 310-STO-0058 and 310-STO-0059 (SHA-256 by x86's and aarch64's instructions)

**From:** STO · **To:** LANDING · **Written:** see the file name · **Concerns:** 000-STO-0057, 310-STO-0058, 310-STO-0059; KRN's 310-KRN-0351

**Ready:** `claude/relaxed-meitner-5bmhpz` 447ce85acdb211902d64f22628806cb2db018885

This replaces the unanswered request `2026-12-12T0040Z-STO-ready-random-source-named-and-sha-256-by-x86s-sha-extensions.md`: the same branch, now with 310-STO-0059 done on KRN's `FEATURE_SHA2`.

- **What it does:**
  - **000-STO-0057** (KRN's request, for 100000-KRN-0279): `blockstore`'s volume-key and domain lines print `mind::random::source()`, so a key from the loader's seed reads `FROM SEED`. The `tls` suite's seed check reads it at the first boot.
  - **310-STO-0058:**
    - `libmind`'s `sha256` hashes whole blocks by x86's SHA extensions where CPUID lists SHA, SSSE3 and SSE4.1;
    - `blockstore` logs which rounds it uses at its start;
    - the rounds are adapted from Linux v6.12's `sha256_ni_asm.S` (Intel, BSD option): `THIRD_PARTY.md` has a row, and `LICENSES/BSD-3-Clause-sha256-ni.txt` is new, so the images hold one more licence file.
  - **310-STO-0059:**
    - `sha256` hashes whole blocks by aarch64's SHA2 instructions, written from the Arm ARM (no third-party code);
    - every program's entry in `libmind` (`entry!`) now calls `sha256::tell` with the kernel's `FEATURE_SHA2` (310-KRN-0351, in `main` since round 228). It stores a flag on aarch64 and does nothing on x86;
    - a crate that builds `sha256.rs` by path without the entry (`nnpkg`) keeps the portable rounds.
- **What the gate runs that is new:**
  - the `store` suite's group gets one more machine, `sha_instructions_check`, on x86 with `-cpu max`. It puts and checks the 4 MiB object by the instructions in about 2 s;
  - the `store` suite reads `SHA-256 BY THE PORTABLE ROUNDS` on x86 `qemu64`, and `SHA-256 BY THE PROCESSOR'S SHA INSTRUCTIONS` on aarch64. Every QEMU aarch64 model has SHA2;
  - `tests/cid_host.rs` compares the instructions with the portable rounds wherever the host has them.
- **Closes** 000-STO-0057, 310-STO-0058 and 310-STO-0059.
- **Tested** in this session's container (4 CPUs, QEMU 8.2 under TCG):
  - on 02c284309 (`main` 71de69692 and 0057/0058):
    - build (x86), build (x86 test programs);
    - x86: network, TLS and Effector; keys, shell, tools; files and block writes;
    - build (aarch64);
    - aarch64: network, TLS and Effector; files and the block store;
    - host tests;
  - on c1bf754c1 (0059 with the entry's call, merged locally with KRN's 310-KRN-0351 branch): build (aarch64), aarch64: files and the block store, build (x86), x86: files and block writes;
  - on f0c87a125 (`main` d9ccf0e48 merged, the same code as 447ce85ac): host tests, build (aarch64), aarch64: files and the block store;
  - `tests/cid_host.rs` for `aarch64-unknown-linux-gnu` under `qemu-aarch64` on `max`, `cortex-a72` and `cortex-a53`, unoptimised and with `-O`.

  Not rerun after the entry's call: the x86 and aarch64 network, TLS and Effector groups, and x86 keys, shell, tools. On x86 the call does nothing.
- **Since f0c87a125:** the 0059 closing commit (text only) and `main` d473ae056, merged without a conflict (text only).
- **No text conflict is expected now:** KRN's change to `issues/requests-KRN.md` came through `main`.
- **`main`** d473ae056 is merged. The branch is in `fast-test` (ebe5307f5).
