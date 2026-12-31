# 205-PRT-0022 — The loader's copied kernel made visible to instruction fetch on aarch64

**Type:** `bootloader`, aarch64 · **Owner:** `PRT` · **Priority:** P1 · **Status:** in progress (2026-12-24) · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-12.1, MC-12.3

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

- [x] The aarch64 QEMU suites pass: AAVMF, U-Boot, EL1 and EL2 entry.
- [x] A test that the maintenance covers the whole loaded range (host test of the range and line arithmetic).
- [ ] On the A733 (with MOB), `MIND>` again with the change, recorded with the loader's build ID.

## Progress, 2026-12-24

Made on `claude/205-PRT-0022-the-loaded-kernel-visible-to-fetch`:

- **The maintenance** (`bootloader/src/fetch.rs`): after the last relocation, `DC CVAU` over the whole loaded range by the line `CTR_EL0` gives, nothing where IDC is set; then DSB ISH, `IC IALLUIS`, DSB ISH, ISB. The whole instruction cache rather than the range, so that no alias of an address is left; DIC then needs no case of its own. It does not depend on the exception level.
- **The memory's kind.** The kernel's pages are `LOADER_CODE` now, not `LOADER_DATA`. Both kernels treat the two kinds alike in the memory map.
- **The attributes.** Where the firmware has `EFI_MEMORY_ATTRIBUTE_PROTOCOL`, the loader reads those of the kernel's pages and lifts a protection from running or writing. A kernel that stays protected is refused as one that does not load, so the other slot is tried and the screen says why. A firmware without the protocol, or one that does not answer it, boots as before.
- **What it says:** `BOOT: KERNEL AT <address>, <n> PAGES: EXECUTABLE`, `MADE EXECUTABLE` or `THE FIRMWARE DOES NOT TELL ITS ATTRIBUTES`.
- **x86** takes the same path but for the caches, which it keeps coherent itself.

**The contract with the firmware:** the pages of `LOADER_CODE` run and may be written until the kernel installs tables of its own. Where the protocol is there, it is checked; elsewhere it is trusted, and the line says so.

`tests/boot_fetch_host.rs`: 5 tests (the line size from `CTR_EL0`, every byte of a range in a cleaned line and no line outside it, the four answers of a firmware).

**Passed at c1a8fff24** (x32, QEMU):
- aarch64 under AAVMF, entered at EL1: "boot and fault containment";
- aarch64 under AAVMF, entered at EL2: "RAM, ACPI and PCI above 4 GiB";
- aarch64 under U-Boot, entered at EL2: "the board from a device tree, under U-Boot";
- x86-64 under OVMF: "boot, display, shell, memory, clock". That OVMF does not tell the attributes.

**In `main` since round 257** (13f6ae31f665, 2026-12-24); every aarch64 group passed in its gate.

**Left:** the A733's run (MOB).

QEMU can show that the change breaks nothing. It does not model the caches, so that the gap is closed rests on the architecture's text and the code.

## Related

- [205-KRN-0345](../issues-done/205-KRN-0345-the-mmus-attributes-switched-under-the-firmwares-tables.done) (the kernel's side), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md).
