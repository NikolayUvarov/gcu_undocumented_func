# 205-PRT-0022 — The loader's copied kernel made visible to instruction fetch on aarch64

**Type:** `bootloader`, aarch64 · **Owner:** `PRT` · **Priority:** P1 · **Status:** open (2026-12-10) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB's review of 2026-12-10 (`PRT/2026-12-10T1524Z-MOB-a733-elf-instruction-visibility-review.md`, `requests-PRT.md` on its branch), for [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md).

- `bootloader/src/main.rs::load_elf` copies and relocates the kernel into `LOADER_DATA`. The aarch64 handoff then branches there after ExitBootServices.
- Nothing cleans the data cache to the point of unification or invalidates the instruction cache over that range. The firmware leaves the MMU and both caches on (A733: `SCTLR=0x30d0180d`). Without that maintenance the architecture does not promise that the fetched instructions are the copied ones.
- The A733 reached `MIND>` with this code on 2026-12-10, and QEMU does not model the gap. No failure is attributed to it.
- **The firmware's memory attributes** for `LOADER_DATA` (executable or not) are a separate contract. They are not inferred from the build's PCDs.

## Plan

1. **The maintenance.** After the last relocation:
   - clean the data cache to the point of unification over the kernel's range, by the line size read from `CTR_EL0`;
   - DSB ISH, invalidate the instruction cache over it, DSB ISH, ISB.

   It is skipped where `CTR_EL0` says IDC/DIC make it unneeded.
2. **The memory attributes.** Ask for executable memory, or state the attributes the firmware must give and check them where UEFI lets the loader read them. The contract is written into the board record.
3. **Both entry levels** (EL1 and EL2) take the same path.

## Acceptance criteria

- [ ] The aarch64 QEMU suites pass: AAVMF, U-Boot, EL1 and EL2 entry.
- [ ] A test that the maintenance covers the whole loaded range (host test of the range and line arithmetic).
- [ ] On the A733 (with MOB), `MIND>` again with the change, recorded with the loader's build ID.

## Related

- [205-KRN-0345](205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.md) (the kernel's side), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md).
