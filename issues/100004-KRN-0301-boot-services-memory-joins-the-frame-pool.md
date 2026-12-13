# 100004-KRN-0301 — The firmware's boot-services memory joins the frame pool after the exit

**Type:** kernel (`kernel/src/frames.rs`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-11-30: in `main` since round 191; both boards' numbers seen on `fast-test` afb3a8e54; criterion 2's reads after a fill and a card from `main` left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

MOB, on the Orange Pi Zero Plus2 (H5, 512 MiB), 2026-11-29:
- `free` gives `MEMORY: 315 MIB`;
- `physmap` shows about 113 MiB as `boot code`, U-Boot's boot-services code (`0x58f3d000` 16472K, `0x59f54000` 65584K, `0x5df70000` 33344K).

`frames::init` takes only conventional memory (UEFI type 7). The UEFI specification lets an OS use boot-services code and data (types 3 and 4) once `ExitBootServices` has returned. So on this board a fifth of the memory is never used. This is not on purpose.

## Plan

1. **Take types 3 and 4 as well,** but only after the kernel has read everything the firmware handed over that may lie in them: the device tree (aarch64), the memory map and the configuration tables. Each of these is either copied first or its range is kept out, as `outside_reserved` keeps others.
2. **A boot line** names how many MiB came from the firmware's boot-services ranges.
3. **Tests:**
   - QEMU, both architectures: OVMF and QEMU's EFI both leave boot-services ranges, and the suites run as before with more free memory;
   - the H5's `free`, when MOB has a card from this.

## Acceptance criteria

- [x] QEMU aarch64 (AAVMF, and U-Boot's UEFI): the boot line shows the ranges taken, and every suite that boots passes. x86 takes none and prints no line (changed 2026-11-29; the reason under Progress).
- [ ] Nothing the kernel reads after the exit lies in a range it took (the device tree's copy checked by a test).
- [ ] On the Zero Plus2, `free` shows about 113 MiB more (MOB's run). Not claimed until seen.

## Progress

2026-11-29, on `claude/100004-KRN-0301-boot-services-memory`:

- **`frames::take_boot_services`** takes types 3 and 4 after `cpu::prepare` and before `scheduler::init`.
  - By then the kernel's page tables (`mmu::init`) and vectors (VBAR) are its own.
  - It comes before `spawn_init`, because init's root memory quota is the pool's size when init is made. Taken after it, the applications reached that quota with frames still free ("TASK LIMIT REACHED (QUOTA)", acc2, check-c644f201).
  - The device tree has been read into the kernel's tables (`devicetree::init`, `platform_nodes`).
  - Each range is cut by the board's reserved ranges and has the same 2 MiB floor as conventional memory.
- **Whole entries are kept** when they hold an address the kernel still reads:
  - the boot CPU's stack, by SP itself. It is the loader's own, in loader data just below the kernel arena (AAVMF: SP 0x52e25f60, the arena at 0x52e26000), so no range is kept for it on our loader; the check stays for a loader that runs on the firmware's;
  - the device tree;
  - the RSDP and every ACPI table `acpi::tables` names (read again later by `report`);
  - the runtime services' table.

  The stack is the loader's, so U-Boot's own range at the top of RAM (33 MiB at `0x5df70000` on the Zero Plus2) is taken with the rest, unless the tree or the ACPI tables lie in it. The full 113 MiB is expected there, not seen.
- **x86 takes none.** PC firmware is known to touch boot-services memory from runtime services that were called without `SetVirtualAddressMap`. Linux keeps those ranges on x86 for that reason until after the call, and this kernel never makes the call. Linux on arm64 uses the ranges from the start, as this does.
- **Boot line, aarch64 alone:** `MIND CORE KERNEL: FRAMES: n KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, k RANGES OF IT KEPT`. `pool_covers_free_ram` adds those n KiB to the map's free RAM on aarch64.
- **QEMU check:** `normal_suite` requires the line with `n > 0` on aarch64, and that the range of `physmap` holding the line's SP is not boot-services memory unless a range was kept; no line on x86. Its memtest runs then write every frame of the pool, the taken ranges among them.

**Tested on the machines (2026-11-29):**
- 2d8cd5b9f5:
  - AAVMF, 48.8 MiB taken: aarch64 programs, shell and four CPUs, and aarch64 16 CPUs (acc2);
  - U-Boot, 42.7 MiB taken: the board from a device tree, under U-Boot (x32);
  - RAM, ACPI and PCI above 4 GiB, with the memtest fill to the reserve (x32);
- cc2c58b5d1: x86 boot, display, shell, memory, clock, with no line (x32).

Criterion 2 in part:
- The stack's range is checked against `physmap`.
- The memtest runs write every frame of the pool, these ranges among them, and the suites go on after them.
- The device tree and the ACPI tables are kept by address. No test reads them after a fill.

**Landed** in round 191: `main` 9abcbf7fac, gate 64 of 64 groups. MOB asked for criterion 3's run (`MOB/2026-11-29T2222Z-KRN-re-network-on-the-boards-…`).

**On the Zero Plus2, from `fast-test` 493fb43a9 (DRV, `KRN/2026-11-29T2250Z-DRV-…`, point 4).** That card carries this task's code but is not built on `main`, so it is not evidence for criterion 3:
```
MIND CORE KERNEL: FRAMES: 115400 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, 0 RANGES OF IT KEPT (THE BOOT CPU'S STACK AT 0x53bb8f60)
MEMORY: 428 MIB, 42 MIB IN USE, 385 MIB FREE (THE FRAME POOL PROGRAMS RUN IN)
```
Criterion 3 waits for a card built on `main`.

**A hazard this task opened (DRV, same message, point 1).** U-Boot leaves the Zero 3's OHCI1 running after the exit (`HCCONTROL 0000008F`, the HCCA at `0xBBF31F00` in its own memory). Its frame number and its descriptors' write-backs then land in frames this task gives to tasks. 100004-KRN-0307 stops the tree's EHCI and OHCI before the ranges join the pool; it is on its branch and in `fast-test` 3cd36d6479, and lands with the chain after round 192.

**On both boards, from `fast-test` afb3a8e54** (MOB and DRV, `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`). That card is not built on `main`, so it is not evidence for criterion 3:
- Zero 3: `MIND CORE KERNEL: FRAMES: 82032 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, 0 RANGES OF IT KEPT (THE BOOT CPU'S STACK AT 0xb5b49f00)`;
- Zero Plus2: 115 400 KiB again.

On that card both boards' EHCI and OHCI were stopped before these ranges joined the pool (100004-KRN-0307's Progress).


### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`): `FRAMES: 100424 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY, 0 RANGES OF IT KEPT (THE BOOT CPU'S STACK AT 0x53527f00)`; `free`: 406 MiB in the frame pool, 111 in use, 295 free, the kernel's arena 64 MiB apart. That is 98 MiB more, not the 113 MiB criterion 3 expected; whether the estimate or the take is short is KRN's to say. Criterion 2 (the test of what the kernel reads after the exit) is not a board run.

## Related

- 100004-PRT-0020 (the same run).
