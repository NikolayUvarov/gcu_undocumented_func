# 310-STO-0059 — SHA-256 by aarch64's SHA2 instructions where the processor has them

**Type:** library (`libmind` `sha256`) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** a bit of `BootInfo.cpu_features` for SHA2, asked of KRN in [requests-KRN.md](requests-KRN.md) (2026-12-11) · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B "scale" · **Constitution:** MC-4.2, MC-12.1, MC-12.2

Split from [310-STO-0058](../issues-done/310-STO-0058-sha-256-by-the-processors-instructions.done), which did x86.

## Problem

- **aarch64 hashes in the portable rounds.** Since 310-STO-0058, `libmind`'s SHA-256 hashes whole blocks by x86's SHA extensions where CPUID lists them. On aarch64 it always takes the portable rounds.
- **Its processors have the instructions.** ARMv8's SHA2 (`SHA256H`, `SHA256H2`, `SHA256SU0`, `SHA256SU1`) does two rounds an instruction:
  - QEMU's `-cpu max`, the aarch64 suites' processor, where the store suite's 4 MiB object took over 240 s to check on the slowest gate machine (`requests-STO.md`, 2026-10);
  - the H5 boards' Cortex-A53s and the A733's A55s;
  - not the Raspberry Pi 4's A72.
- **A program cannot ask.** At EL0, `MRS` of `ID_AA64ISAR0_EL1` is undefined, so the program would fault. Only the kernel can say whether SHA2 is there.

## Plan

1. **KRN's bit.** Once `common/abi.rs` has a bit of `cpu_features` for SHA2 (`ID_AA64ISAR0_EL1.SHA2`, bits 15:12, not 0), `sha256`'s `instructions()` reads it on aarch64.
2. **The rounds.** Hash whole blocks by the SHA2 instructions, as Linux's `arch/arm64/crypto/sha2-ce-core.S` does.
   - Program code is built for `aarch64-unknown-none-softfloat`, which never uses a V register, so the asm uses its own. The kernel saves them with every task's state (`context.rs`).
   - On a host, the asm declares them.
3. **The store's line** says which one it uses, as on x86. The `store` suite on aarch64 reads `… BY THE PROCESSOR'S SHA INSTRUCTIONS` under `-cpu max`, and the portable rounds on a processor without SHA2 (`cortex-a72`).

## Acceptance criteria

- [ ] Host (an aarch64 host, where there is one): the instructions equal the portable rounds at every length up to four blocks and at longer ones, in one call and in pieces, and pass the FIPS examples (`tests/cid_host.rs`).
- [ ] QEMU, aarch64 with `-cpu max`: the store logs the instructions, and the 4 MiB object gets the reference root and reads back whole. Its times are printed.
- [ ] QEMU, aarch64 `cortex-a72`: the store logs the portable rounds.
- [ ] Not claimed: any real board's speed, which is not measured here (MC-12.1).

## Related

- [310-STO-0058](../issues-done/310-STO-0058-sha-256-by-the-processors-instructions.done): x86's SHA extensions.
- [310](310-the-index-on-the-medium.md): scale.
