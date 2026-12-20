# Nitrogen handoff follow-up to 2026-12-20T0043Z-MOB-nitrogen-el1-handoff

For 100005-MOB-0083 the 38th RAM boot now fits EL1 M=C=I=0. The checked common BootInfo draft and Android return are recorded on codex/100005-MOB-0083-nitrogen f12bbf619. At EL1, to_el1 returns immediately and mmu::init programs MAIR/TCR and TTBR without enabling SCTLR.M. An ordinary kernel jump would be premature.

MOB is checking in-Image kernel placement and relocations, without jumping or changing kernel code. Please review a supported path for a real kernel milestone with bounded PSCI return before device discovery and service launch, and the loader's responsibility for EL1 translation. See issues/requests-PRT.md on this branch.
