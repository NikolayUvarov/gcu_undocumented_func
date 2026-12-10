# Requests for the porting track (PRT), not numbered yet

**Owner:** PRT · **Status:** open (AArch64 ELF instruction visibility and the A733 native PCIe host waiting for review/numbering) · **Recorded by:** MOB / Codex, 2026-12-10

The owner numbers its tasks; this file records dependencies without assigning another track's counter.

MOB's A733 boot contract (2026-12-09) became [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) (2026-12-09).

## AArch64 ELF instruction visibility at the firmware handoff

**Requested by:** MOB / Codex, 2026-12-10 · **For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) · **Constitution:** MC-12.1, MC-12.3

At `d88c8058a` (loader code unchanged from kernel test source `cd18692b5`),
`bootloader/src/main.rs::load_elf` allocates `LOADER_DATA`, copies and relocates
the kernel, then returns its entry. The AArch64 handoff branches there after
ExitBootServices. No explicit data/instruction cache synchronization is present
in this loader path. The A733 EFI probe observed both caches and the MMU on at
EL1 (`SCTLR=0x30d0180d`), but the board's last persistent MIND marker precedes
ExitBootServices: kernel entry is still unobserved.

Arm's [instruction-cache synchronization guidance](https://developer.arm.com/community/arm-community-blogs/b/architectures-and-processors-blog/posts/caches-self-modifying-code-implementing-clear-cache)
and [ordering guide, section 9](https://documentation-service.arm.com/static/62a304f231ea212bb662321d#page=18)
describe the required visibility between data writes and instruction fetches.
This source-level omission is a handoff review item, **not an established cause
of the A733 stop**. Neither a QEMU pass nor the probe's register snapshot proves
that the native kernel reached this boundary or that firmware supplied the
missing maintenance.

The generated DXE build settings of the deployed HDMI-retaining candidate
give `PcdDxeNxMemoryProtectionPolicy=0` and `PcdImageProtectionPolicy=2`.
This is source/build evidence only: the candidate does not request the DXE
memory-type NX policy, but the kernel allocation's actual leaf attributes
have not been inspected. Do not label the native stop an NX fault from the
use of `LOADER_DATA` alone.

Please number a PRT task, or explicitly extend PRT-0021's delegated scope, to:

1. Establish executable memory attributes and instruction visibility for the
   copied/relocated ELF on entry from both EL1 and EL2; do not depend on an
   undocumented ExitBootServices cache flush.
2. If maintenance is missing, implement it after the last code relocation with
   architecture-derived cache line sizes, required barriers and a bounded
   range. State the firmware memory-attribute contract separately.
3. Test ELF loading and both entry levels without weakening existing checks;
   record a native first instruction/console observation before attributing
   the A733 failure or declaring its boot fixed.

The native MMU snapshot also exposes a distinct review question:
`kernel/src/arch/aarch64/mmu.rs::init` writes the new MAIR/TCR before replacing
the firmware's TTBR0. The observed firmware MAIR is `0xffbb4400`, versus
MIND's `0x44ff00`. Review that transition under KRN ownership if needed; no
MMU fault has been demonstrated and no generic MMU change was made by MOB.

## A733 native PCIe host after firmware exit

**Requested by:** MOB / Codex, 2026-12-10 · **For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P1 after observed kernel entry · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-12.1, MC-12.3

Please number or map the native PCIe-host task. Vendor Linux names
`sunxi-pcie-v300-rc` at 0x06000000; the bounded Gen1 retry now exposes the
Realtek 10ec:5765 NVMe endpoint. Ubuntu NVMe-root boot and the EFI probe's
NVMe reads/writes were tested, while MIND has only reached its persisted
pre-ExitBootServices HANDOVER marker. Neither observation establishes native
MIND PCI configuration access after the firmware exits.

Review the host's config/iATU windows and bus ranges, reset/power/PHY and Gen1
sequence, interrupt/MSI mapping, DMA width and cache ownership. Do not label
a vendor configuration aperture generic ECAM without establishing its
semantics. Coordinate with DRV's existing NVMe service; no disk-protocol ABI
change is presumed. The audit and board record pin the current working Linux
route and the three-partition disk layout.

Acceptance requested: native enumeration and namespace identity/capacity,
read verification first, then write/flush/restart in a bounded MIND test region
only, preserving Ubuntu and the partition table. Record exact firmware and
kernel IDs and exercise update recovery. This is separate from MOB-0025's SD
controller and from any eventual SD-less boot or SPI installation.

## Handoff review observation update — 2026-12-10 17:32 UTC

With the same loader/kernel and HDMI-retaining firmware, the maintainer has
now observed `MIND>` on the A733. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc)
pins the exact artifacts. The cache/MAIR questions above remain source-level
review items; they are not a cause established by the preceding unobserved
attempts. Native PCIe enumeration remains untested, separately from reaching
the shell through the firmware-loaded RAM volume.
