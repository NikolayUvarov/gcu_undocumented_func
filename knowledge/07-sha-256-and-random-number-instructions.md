# 07 — SHA-256 and random-number instructions on x86-64 and AArch64

**Revision:** 2026-12-16, `main` 9d68be0fa. **Track:** `STO`. **Why:** the store hashes every block with SHA-256 and draws its volume key and memory domains' keys from the processor's random-number instruction where there is one. Tasks 310-STO-0058, 310-STO-0059 and 000-STO-0057 learned which processors have these instructions, how MIND Core finds out, and which QEMU models offer them. This file records those facts.

**How to read it.** Each fact names its source and the configuration it holds for. "QEMU" means QEMU 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.20) under TCG, in this track's cloud container. No board's processor was checked for any fact here (MC-12.1). A line marked **guess** was not observed.

## 1. x86-64

| Fact | Source |
|---|---|
| The SHA extensions are CPUID leaf 7, subleaf 0, EBX bit 29. MIND Core's rounds also need SSSE3 and SSE4.1: leaf 1, ECX bits 9 and 19. All three are asked once. | `libmind/src/sha256_instructions.rs`, lines 52–58 |
| Whole blocks are hashed by `sha256rnds2`, `sha256msg1` and `sha256msg2`. The rounds are adapted from Linux v6.12's `arch/x86/crypto/sha256_ni_asm.S`, Copyright (c) 2015 Intel Corporation, under its BSD option. | 310-STO-0058; [THIRD_PARTY.md](../THIRD_PARTY.md); `LICENSES/BSD-3-Clause-sha256-ni.txt` |
| RDRAND is CPUID leaf 1, ECX bit 30. `mind::random` retries it up to 16 times and refuses the all-zero and all-one values. It falls back to the kernel's generator seeded by the loader (`FEATURE_SEEDED`), else fails closed. | `libmind/src/random.rs` |
| On the platform's soft-float target, the asm uses XMM registers the compiler never allocates there. The kernel saves them with every task's state. | 310-STO-0058's resolution |

**QEMU's models**, as CPUID reports them to a static test program under `qemu-x86_64` (user mode, 2026-12-16):

| `-cpu` | RDRAND | RDSEED | SHA | SSSE3 | SSE4.1 |
|---|---|---|---|---|---|
| `qemu64` (the suites' default) | no | no | no | no | no |
| `qemu64,+rdrand` (used where a memory domain's key is needed, 308-STO-0023) | yes | no | no | no | no |
| `max` | yes | yes | yes | yes | yes |

The system emulator agrees for `qemu64` and `max`. The `store` suite logs `[BLOCKSTORE] SHA-256 BY THE PORTABLE ROUNDS` on `qemu64`. With `-cpu max`, `sha_instructions_check` logs `… BY THE PROCESSOR'S SHA INSTRUCTIONS` (310-STO-0058).

**Speed:**
- **Natively,** on the container's Xeon (2.10 GHz then), 32 MiB hashed in 33 ms by the instructions and in 141 ms by the portable rounds. This was a one-off measurement, and its program was not kept (310-STO-0058).
- **Under TCG,** the instructions saved no time the suites can see: a 4 MiB object was put in 1 s and checked in 2 s with them and without them.

## 2. AArch64

| Fact | Source |
|---|---|
| SHA2 is `ID_AA64ISAR0_EL1` bits [15:12]; RNDR is bits [63:60]. The kernel reads the register and reports `FEATURE_SHA2` and `FEATURE_ENTROPY` in `BootInfo.cpu_features`. Programs do not read ID registers; libmind's entry passes the bit on (`sha256::tell`). | `kernel/src/arch/aarch64/cpu.rs`, line 292; `common/abi.rs`, line 217; 310-KRN-0351 |
| Whole blocks are hashed by `SHA256H`, `SHA256H2`, `SHA256SU0` and `SHA256SU1`. The asm was written from the Arm Architecture Reference Manual's definitions and uses V registers the compiler never allocates on the platform. | 310-STO-0059 |
| On a Linux host the bit comes from `is_aarch64_feature_detected!("sha2")`. | `libmind/src/sha256_instructions.rs`, line 281 |

**QEMU's models**, as `AT_HWCAP` (`HWCAP_SHA2`, bit 6) and `AT_HWCAP2` (`HWCAP2_RNG`, bit 16) report them to a static test program under `qemu-aarch64` (user mode, 2026-12-16). These are every model `qemu-aarch64 -cpu help` lists:

| `-cpu` | SHA2 | RNDR |
|---|---|---|
| `a64fx`, `cortex-a35`, `cortex-a53`, `cortex-a55`, `cortex-a57`, `cortex-a72`, `cortex-a76`, `cortex-a710`, `neoverse-n1` | yes | no |
| `max`, `neoverse-n2`, `neoverse-v1` | yes | yes |

- **No model lacks SHA2, and neither feature can be switched off.** QEMU refuses `cortex-a72,sha2=off`, `max,sha2=off`, `max,rng=off` and `cortex-a72,rng=on`: "Property '…' not found". So MIND Core's portable rounds under the platform on AArch64 cannot be tested in QEMU 8.2.2 by choosing a model, and they were not tested (310-STO-0059).
- **Missing RNDR can be tested.** The seed check in the `tls` suite runs on `cortex-a72` for that reason. The store's volume key there reads `[BLOCKSTORE] VOLUME KEY MADE FROM SEED, …` (000-STO-0057).

**Speed under TCG:**
- **The 4 MiB object's checks** in "aarch64: files and the block store" took 1–2 s each with SHA2 and 2 s without it.
- **A full medium's mount** took 333, 351 and 470 ms with SHA2 and 493 ms without it (310-STO-0059).

Under `qemu-aarch64`, two versions of the code hashed 64 MiB within 10 % of each other: before and after the instructions moved to their own file. So the spread between runs is not in the rounds.

**Boards, not observed:**
- **guess:** the Raspberry Pi 4's Cortex-A72 (BCM2711) is commonly reported to lack the Cryptography Extension, so there the bit would be clear and the portable rounds would hash. No Raspberry Pi 4 ran this build.
- **guess:** a Cortex-A53, such as the Orange Pi Zero 3's, implements Armv8.0-A, while RNDR (FEAT_RNG) is an Armv8.5-A feature. So its store should read `FROM SEED`. No board ran this build (000-STO-0057).

## 3. A negative result

**The asm was first in `libmind/src/sha256.rs`, and its landing was returned** (the round of 2026-12-12 05:05, candidate 2d5dd37d9). `nrl-lab` includes that file by path under `#![forbid(unsafe_code)]`, and so do `nnpkg`, `linkproto` and host tests.

**The fix:** the instructions now live in `libmind/src/sha256_instructions.rs`, which only libmind includes. `sha256.rs` keeps the portable rounds with no unsafe code (310-STO-0058's resolution).

**The lesson:** a source file that other crates include by path cannot take `unsafe` or asm.
