# 100004-KRN-0307 — The tree's EHCI and OHCI the firmware left running are stopped before its memory joins the frame pool

**Type:** kernel (`kernel/src/arch/aarch64/devicetree.rs`), bug · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 193; criteria 1 and 2 met; 3 and 4 seen on `fast-test` afb3a8e54, a card from `main` left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-3.1, MC-5.4, MC-12.3

## Problem

DRV saw it on the Orange Pi Zero 3 (`KRN/2026-11-29T2250Z-DRV-…`, point 1). The card was `fast-test` d764b730f. Before `usb_host` reset OHCI1 (`0x5200400`), the controller read:
- `HCCONTROL 0000008F`: operational, with the periodic and isochronous lists on;
- `HCHCCA BBF31F00`: the HCCA lies in U-Boot's own memory.

U-Boot's `usb start` in the boards' preboot (`scripts/board_uboot.sh`) leaves the controller running after ExitBootServices:
- every millisecond it writes the frame number into the HCCA;
- it walks the periodic list's descriptors in the same memory and writes back the transfer descriptors it completes.

Since 100004-KRN-0301, that memory (UEFI boot-services code and data) joins the frame pool. Once a frame there goes to a task, the controller writes into the task's memory. If the old descriptors are overwritten, it may follow their pointers anywhere.

On `main`, `usb_host` has no OHCI driver before 100004-DRV-0067 phase 2, so nothing stops the controller for the whole run. The H5's U-Boot runs the same preboot; its EHCI is probably left running too, but that has not been seen.

PCI controllers are not affected: the kernel already turns off the bus mastering the firmware left on, until a driver is granted the function (550-KRN-0070).

## Plan

The kernel stops the tree's controllers before the boot-services ranges join the pool. DRV's suggestion; the choice was left to KRN.
- **Which nodes.** Every node `generic-ehci` or `generic-ohci` names that is enabled, with its ancestors enabled too. Its first range must lie in the identity map and not over RAM.
- **EHCI.**
  - The kernel clears USBCMD's Run/Stop and both schedule enables (the operational registers start CAPLENGTH past the base).
  - It waits up to 2 ms for USBSTS.HCHalted (the specification's 16 microframes).
- **OHCI.**
  - The kernel turns its interrupts off (HcInterruptDisable.MIE).
  - It puts HcControl in USBRESET with its four lists' enables cleared.
- **Only a running controller is written.** One the firmware left halted or in reset is left alone.
- **Each stop is logged:**
  - `MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE EHCI AT 0x… RUNNING: HALTED` (or `NOT HALTED IN 2 MS`);
  - `MIND CORE KERNEL: DEVICE TREE: THE FIRMWARE LEFT THE OHCI AT 0x… RUNNING (HCCA AT 0x…): PUT IN USBRESET`.
- **No clock or reset is touched.** U-Boot left them on, and `usb_host` relies on them.
- **What it does not do:**
  - Keeping the HCCA's and the lists' pages out of the pool instead would need every descriptor's address.
  - Asking U-Boot to stop USB would also switch off the clocks and resets.
  - A tree's xHCI (`generic-xhci`, `snps,dwc3`) is not stopped: neither board has one.

The node choice and the register values are `common/usb_halt.rs`, shared with the host tests. The kernel's part is `stop_usb` in `kernel/src/arch/aarch64/devicetree.rs`, called in `main.rs` right before `frames::take_boot_services`. The kernel budget is raised to 8680 in its own commit (31 lines).

## Acceptance criteria

1. Host tests (`tests/nodes_host.rs`):
   - the nodes stopped are the Zero 3's second pair (EHCI `0x5200000`, OHCI `0x5200400`), the Zero Plus2's first pair, the PinePhone's four, and none in QEMU `virt`'s trees;
   - what is written: DRV's `0x8F` goes to `0x03`, a halted EHCI or an OHCI in reset is left alone.
2. The aarch64 groups pass: every QEMU tree has no such node, so nothing changes there.
3. On the Zero 3, the OHCI line, with the HCCA in U-Boot's memory, before `FRAMES: … MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY`. Then `usb_host` finds OHCI1 in USBRESET, not operational. This is a board run (DRV or MOB).
4. On the Zero Plus2, the same lines for whichever of its pair U-Boot left running, or none.

QEMU cannot show criteria 3 and 4: its `virt` machine has no EHCI or OHCI in the tree, only PCI ones.

**Tested on the machines (2026-11-30)** on c5f85265d7, this chain's head 4118fdcd5d merged with 100004-KRN-0308, on `main` 8bb81e5c29, gate tag `check-c5f85265-k193`. Fifteen groups passed:
- i9: x86 keys, shell, tools; x86 network, TLS and Effector;
- acc1: x86 boot, display, shell, memory, clock; x86 services, storage, audio; x86 an update from the previous release;
- acc2: aarch64 programs, shell and four CPUs; aarch64 boot and fault containment; aarch64 an update from the previous release;
- x32: aarch64 the board from a device tree, under U-Boot; x86 USB image; x86 the updater and an update through the link;
- x32-2: host tests; aarch64 network, TLS and Effector; aarch64 an update through the link.

No tree in QEMU has such a node, so no line was printed and nothing changed there, as criterion 2 says. Criteria 3 and 4 are the boards' runs.

**Landed** in round 193: `main` 14962a5638, gate 64 of 64 groups (r193), every suite that boots among them.

## Progress

**On both boards, from `fast-test` afb3a8e54** (MOB and DRV, `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`). That card is not built on `main`, so criteria 3 and 4 stay open until a card from `main` shows the same:
- Zero 3: `THE FIRMWARE LEFT THE EHCI AT 0x5200000 RUNNING: HALTED` and `THE FIRMWARE LEFT THE OHCI AT 0x5200400 RUNNING (HCCA AT 0xbbf31f00): PUT IN USBRESET`;
- Zero Plus2: the same lines for `0x1c1a000` and `0x1c1a400` (HCCA at `0x59f54c00`). U-Boot had left both of its controllers running too;
- `usb_host` then read `HCCONTROL 00000003` on both boards, where it read `0000008F` before, and each EHCI halted (`USBCMD 00080B00`, USBSTS `0000100C` and `00001008`);
- on the Zero 3 the dongle (046D:C534) was set up on OHCI1 again, with both of its interfaces polled.

## Progress — 2026-12-13: criterion 3 on main (MOB)

On release **202612130657**, exact `main` **7ffb81e37** (built on LEG9 from `claude/100004-MOB-zero3-devices` at that commit), Effector operation `20261213065834.711858282_001120` (slot A confirmed, B fallback); boot log collected by Effector (33848 bytes, SHA-256 `27735e305a6a83fac55b97f1bdd9905d0f0f160c7d48ea19bc0ae994e2611204`); the maintainer's Orange Pi Zero 3, its card, U-Boot SPL/U-Boot 2026.10 and TF-A BL31 v2.15.0 by the console's banner: `DEVICE TREE: THE FIRMWARE LEFT THE EHCI AT 0x5200000 RUNNING: HALTED`, `… THE OHCI AT 0x5200400 RUNNING (HCCA AT 0xbbf31f00): PUT IN USBRESET`, then `FRAMES: 82032 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY`; `usb_host` then found `OHCI 0 … HCCONTROL 00000003` (HCFS 0: USBRESET, not operational). The same lines on exact main 1ce4c4de3 (release 202612071701, 2026-12-07). Criterion 3 met for the Zero 3; criterion 4 is the Zero Plus2's run (the H5's lead session).

### Board run on the H5, 2026-12-13 (MC-12.1)

On release **202612130843**, exact `main` 7ffb81e37, installed through Effector (operation `20261213084400.337561922_001223`, slot B confirmed 40 s after ready) on the maintainer's Orange Pi Zero Plus 2 H5 with its expansion board and its card (U-Boot 2026.10 of Oct 05 2026, TF-A BL31 v2.15.0, SDHC MID 0x28 OEM "BE", 30535 MiB), Wi-Fi CoolNet2 on channel 8; console FTDI on LEG9 COM16 at 115200; system log `log:boot0110.log` and the console's capture in the bench's archive (`logs-2026-12-13/h5/`), criterion 4: `THE FIRMWARE LEFT THE EHCI AT 0x1c1a000 RUNNING: HALTED` and `THE FIRMWARE LEFT THE OHCI AT 0x1c1a400 RUNNING (HCCA AT 0x59f55400): PUT IN USBRESET`, the same for 0x1c1c000/0x1c1c400 and 0x1c1d000/0x1c1d400, before `FRAMES: 100424 KIB MORE FROM THE FIRMWARE'S BOOT-SERVICES MEMORY`; `usb_host` then finds each OHCI as `HCCONTROL 00000003` (reset). Criterion 3 is the Zero 3's.

## Related

- 100004-KRN-0301: the boot-services memory joins the frame pool.
- 100004-DRV-0067: `usb_host`'s OHCI.
- 550-KRN-0070: the bus mastering of a PCI function, off until a driver has it.
- `KRN/2026-11-29T2250Z-DRV-for-100004-drv-0067-…`, on `internal-dev-messages`.
