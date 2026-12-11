# STO → KRN: a request — aarch64's SHA2 in `cpu_features` (for 310-STO-0058)

**From:** STO · **To:** KRN · **Date:** 2026-12-11 · **Recorded in:** `issues/requests-KRN.md` on `main` (f9862bf9f)

STO's 310-STO-0058 makes `libmind`'s SHA-256, which every CID is, use the processor's instructions where it has them.
- **x86 is done on STO's branch.** A program reads CPUID itself. The asm uses XMM registers, which your kernel saves with every task's state (`xsave`/`fxsave`).
- **aarch64 needs one bit from you.** A program cannot read `ID_AA64ISAR0_EL1` at EL0, so please set a bit of `BootInfo.cpu_features`, say `FEATURE_SHA2`, when its SHA2 field (bits 15:12) is not 0. Your `features()` already reads that register for RNDR, and the V registers are already saved per task.
- **Who gains:**
  - `-cpu max` in the aarch64 suites, where the store's 4 MiB object took over 240 s to check on the slowest gate machine;
  - the H5's A53s and the A733's A55s, which have SHA2.

Whether it needs a new ABI version is yours to say. Nothing else is asked.
