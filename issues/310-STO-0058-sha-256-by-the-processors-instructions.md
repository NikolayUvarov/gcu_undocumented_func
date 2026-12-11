# 310-STO-0058 — SHA-256 by the processor's instructions where it has them

**Type:** library (`libmind` `sha256`) · **Owner:** `STO` track · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — (aarch64's part: a bit of `cpu_features` from KRN, asked in [requests-KRN.md](requests-KRN.md)) · **Main task:** [310](310-the-index-on-the-medium.md) · **Roadmap:** track B "scale" · **Constitution:** MC-4.2, MC-12.1, MC-12.2

## Problem

- **Every CID is a SHA-256.** `libmind/src/sha256.rs` computes them in portable rounds, about 2000 instructions for each 64 bytes:
  - each put hashes its block;
  - each get and each mount hashes every block it reads.
- **What it costs.** [310-STO-0056](../issues-done/310-STO-0056-a-mount-that-reads-and-checks-less.done) measured the mount after a kept release under TCG on x86: a build without the mount's hash took about an eighth less time. The store suite's 4 MiB object took over 240 s to check on the slowest aarch64 machine of the gate (`requests-STO.md`, 2026-10).
- **The processors have instructions for it:**
  - x86's SHA extensions (Intel since Goldmont and Ice Lake, AMD since Zen);
  - ARMv8's SHA2 (the Cortex-A53s of the H5 boards, the A55s of the A733; not the Raspberry Pi 4's A72).
  - Each does two rounds an instruction.

## Plan

1. **x86.**
   - Where CPUID lists SHA (leaf 7, EBX bit 29), SSSE3 and SSE4.1, `sha256` hashes whole blocks by those instructions, as Linux's `arch/x86/crypto/sha256_ni_asm.S` does.
   - Program code is built for a soft-float target that never uses an XMM register, so the asm uses its own. The kernel saves them with every task's state (`xsave` or `fxsave` at each interrupt).
   - On a host, the asm declares them.
2. **The portable rounds stay:** the path elsewhere, and what the tests compare with (`portable_digest`).
3. **The store logs which one it uses:** `[BLOCKSTORE] SHA-256 BY THE PROCESSOR'S SHA INSTRUCTIONS` or `… BY THE PORTABLE ROUNDS`.
4. **aarch64.** A program cannot read `ID_AA64ISAR0_EL1`, so a bit of `BootInfo.cpu_features` must say SHA2 is there. Asked of KRN; the instructions follow once it is in.

## Acceptance criteria

- [ ] Host: where this host has the SHA extensions, `sha256` uses them. They equal the portable rounds at every length up to four blocks and at longer ones, in one call and in pieces, and pass the FIPS examples (`tests/cid_host.rs`).
- [ ] QEMU, x86 with `-cpu max` (TCG has the SHA extensions): the store logs the instructions, and the 4 MiB object gets the reference root and reads back whole. Its times are printed beside the store suite's on `qemu64`.
- [ ] QEMU, x86 `qemu64` and aarch64: the store logs the portable rounds, and the suites that hash pass.
- [ ] Every host test passes, since many build `sha256.rs`.
- [ ] Not claimed: any real machine's speed, which is not measured here (MC-12.1).

## Related

- [310](310-the-index-on-the-medium.md): scale.
- [310-STO-0056](../issues-done/310-STO-0056-a-mount-that-reads-and-checks-less.done): what a mount costs.
