# 310-STO-0059 — SHA-256 by aarch64's SHA2 instructions where the processor has them

**Type:** library (`libmind` `sha256`) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** 310-KRN-0351 (`FEATURE_SHA2` in `BootInfo.cpu_features`, in landing round 228) · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B "scale" · **Constitution:** MC-4.2, MC-12.1, MC-12.2

Split from [310-STO-0058](../issues-done/310-STO-0058-sha-256-by-the-processors-instructions.done), which did x86.

## Problem

- **aarch64 hashes in the portable rounds.** Since 310-STO-0058, `libmind`'s SHA-256 hashes whole blocks by x86's SHA extensions where CPUID lists them. On aarch64 it always takes the portable rounds.
- **Its processors have the instructions.** ARMv8's SHA2 (`SHA256H`, `SHA256H2`, `SHA256SU0`, `SHA256SU1`) does two rounds an instruction:
  - QEMU's `-cpu max`, the aarch64 suites' processor, where the store suite's 4 MiB object took over 240 s to check on the slowest gate machine (`requests-STO.md`, 2026-10);
  - the H5 boards' Cortex-A53s and the A733's A55s;
  - not the Raspberry Pi 4's A72.
- **A program cannot ask.** At EL0, `MRS` of `ID_AA64ISAR0_EL1` is undefined, so the program would fault. Only the kernel can say whether SHA2 is there.

## Plan

1. **KRN's bit.** 310-KRN-0351 gives `FEATURE_SHA2` (32), set from `ID_AA64ISAR0_EL1.SHA2`; the ABI stays 46. libmind's entry tells `sha256` what the bit says (`sha256::tell`), since `sha256.rs` is also built by path into crates without libmind's `abi` (`nnpkg`). On a host it asks its system (`is_aarch64_feature_detected!`).
2. **The rounds.** Whole blocks are hashed by the SHA2 instructions, written from the Arm Architecture Reference Manual's definitions of `SHA256H`, `SHA256H2`, `SHA256SU0` and `SHA256SU1`. Linux's `sha2-ce-core.S` is GPL-2.0 only, so it is not used.
   - Program code is built for `aarch64-unknown-none-softfloat`, which never uses a V register, so the asm uses its own. The kernel saves them with every task's state (`context.rs`) and lets EL0 use them (`CPACR_EL1.FPEN`).
   - On a host, the asm declares them.
3. **The store's line** says which one it uses, as on x86. The `store` suite reads `… BY THE PROCESSOR'S SHA INSTRUCTIONS` on aarch64, whose QEMU processors (`max`, `cortex-a72`, `cortex-a53`) all have SHA2. QEMU has no 64-bit model without it, unlike the Raspberry Pi 4's A72.

## Acceptance criteria

- [ ] Host, aarch64 under `qemu-aarch64` (`max`, `cortex-a72`, `cortex-a53`): the instructions equal the portable rounds at every length up to four blocks and at longer ones, in one call and in pieces, and pass the FIPS examples (`tests/cid_host.rs`); the x86 host as before.
- [ ] QEMU, aarch64 (`-cpu max`): the store logs the instructions, and the 4 MiB object gets the reference root and reads back whole. Its times are printed.
- [ ] QEMU, x86 `qemu64`: still the portable rounds; with `-cpu max`, still x86's instructions.
- [ ] Every host test and the aarch64 groups that hash pass.
- [ ] Not claimed: a processor without SHA2 under the platform (QEMU has none), or any real board's speed (MC-12.1).

## Progress (2026-12-12)

- The rounds are in `libmind/src/sha256.rs` (module `ce`), with `tell`. Until the entry tells it, the platform keeps the portable rounds.
- Host: equal to the portable rounds under `qemu-aarch64` on `max`, `cortex-a72` and `cortex-a53`, unoptimised and with `-O`. `blockstore` and `nnpkg` build for `aarch64-unknown-none-softfloat`, the former with the 56 instructions.
- Left: the entry's call once 310-KRN-0351 is in `main`, then the `store` suite's line on aarch64 and the QEMU runs.

## Related

- [310-STO-0058](../issues-done/310-STO-0058-sha-256-by-the-processors-instructions.done): x86's SHA extensions.
- [310](310-the-index-on-the-medium.md): scale.
