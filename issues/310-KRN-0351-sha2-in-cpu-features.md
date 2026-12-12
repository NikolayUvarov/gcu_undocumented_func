# 310-KRN-0351 — aarch64's SHA-256 instructions in `BootInfo.cpu_features`

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — · **Roadmap:** 310 (the store's index; STO's hashing) · **Constitution:** MC-1.2, MC-11.1, MC-12.4, MC-12.7

## Problem

STO's request of 2026-12-11, for 310-STO-0059:

- **What STO needs.** `libmind`'s SHA-256 would hash by `SHA256H`, `SHA256H2`, `SHA256SU0` and `SHA256SU1` on aarch64, two rounds an instruction, as it does by x86's SHA extensions.
- **Why the kernel must say it.** Whether the processor has them is `ID_AA64ISAR0_EL1.SHA2` (bits 15:12). At EL0, `MRS` of an ID register is undefined: a program cannot read it.
- **Who gains:**
  - QEMU's `-cpu max`, the aarch64 suites' processor, where the store's 4 MiB object took over 240 s to check on the slowest gate machine;
  - the H5's Cortex-A53s and the A733's A55s, which have SHA2.

## Plan

1. **`common/abi.rs`:** `FEATURE_SHA2` (32) in `BootInfo.cpu_features`.
2. **The aarch64 kernel's `features()`** sets it when `ID_AA64ISAR0_EL1.SHA2` is not 0. It already read that register for RNDR, so the line count does not change (8790 of 8790).
3. **No new ABI version.** The bit is assessed by MC-12.7:
   - **Representation:** the same `u64`. Every earlier kernel left bit 5 clear.
   - **Behaviour:** a program that knows the bit and finds it clear hashes in software, as before, with the same result. A program that does not know it ignores it.
   - **Authority:** none is added. The instructions run at EL0 whatever the bit says; the bit only tells. The kernel already keeps the V registers with every task's state.
   - **Errors:** none new. The kernel sets the bit only when the ID register lists the instructions, so a program that trusts it does not fault.
   - **Resources and timing:** hashing gets faster; nothing else changes.

   A new version would stop every program built for ABI 46 (`ABI MISMATCH`, exit 126) and gain nothing. So `FEATURE_SHA2` is part of ABI 46, and `common/abi.rs` and `docs/api` say so.
4. **`check`'s `security` group** gets a row "SHA-256 instructions":
   - on aarch64 it reads the kernel's bit;
   - on x86 it reads CPUID leaf 7 (EBX bit 29) itself, as a program may.
5. **The `bench` suite** requires the row's ✓ on aarch64. All of QEMU's aarch64 processors the suites use have SHA2.
6. **x86 is left as it is:** a program reads CPUID itself, and STO asked nothing there.

## Acceptance criteria

1. On aarch64 in QEMU (`-cpu max`), `check` shows "SHA-256 instructions ✓ SHA256H is there", read from `cpu_features`.
2. On x86, `check` shows the row with ✓ or ○ (with its reason), as CPUID says, and the suite still passes.
3. The kernel stays within its budget, and `ABI_VERSION` stays 46.
4. STO's `libmind` change (310-STO-0059) reads `FEATURE_SHA2`. That is STO's part, not this task's.

## Progress (2026-12-11)

Built and run on the session's machine, QEMU 8.2 TCG, before the landing gate:

- **aarch64**, `-cpu max`, branch at 644ac82e8:
  - `ARCH=aarch64 ./02_build.sh --fixtures` passed;
  - the `bench` suite passed: `check` 68 passed, 0 failed, 43 skipped;
  - the suite's own check of the row, "SHA-256 instructions ✓ SHA256H is there", passed.

  Criterion 1 is met in QEMU.
- **x86**, the default `qemu64` processor, branch at 4cbd1bee4 (`main` fa8eeb1c3 merged):
  - `./02_build.sh` passed;
  - the `bench` suite passed: `check` 62 passed, 0 failed, 50 skipped;
  - the row read "○ SHA-256 instructions: no SHA256RNDS2 on this processor".

  Criterion 2 is met.
- **The kernel:** 8790 lines of 8790, and `ABI_VERSION` 46. Criterion 3 is met.
- **Not yet seen:** the bit on the H5's A53s or the A733's A55s. QEMU's processor is not theirs (MC-12.1).
- **In `main` since round 228** (22a6170c8, 2026-12-12): the landing gate passed on candidate f816f4975, every group of `scripts/ci_local.sh --list` on the Effector machines.
- **Left:** criterion 1 on the boards' processors, run by whoever has them (MOB). STO's task number is 310-STO-0059; 310-STO-0058 is x86's SHA extensions, done.

## Related

- STO's request in [requests-KRN.md](requests-KRN.md), now taken from it.
- [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md): `FEATURE_SEEDED`, the last bit added (with ABI 42's `RANDOM`).
- [docs/api](../docs/api/README.md#calling-convention): the bits of `cpu_features`.
