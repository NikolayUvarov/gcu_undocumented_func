# 100004-DRV-0067 — `usb_host` on the Allwinner EHCI and OHCI in memory

**Type:** driver · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (phase 1, the EHCI core on the host and in QEMU, done 2026-11-29; phase 2 on a board) · **Blocked by:** [100004-MOB-0002](100004-MOB-0002-the-first-boot-on-the-h5.md) or [0003](100004-MOB-0003-the-first-boot-on-the-h618.md) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md); [100001](100001-telephony-sms-and-calls-through-the-modem.md) (the PinePhone's modem is on USB) · **Constitution:** MC-1.5, MC-2.3, MC-12.1

## Problem

**What `usb_host` drives today:** xHCI controllers on PCI.

**What the Allwinner SoCs have** (the A64, the H5, the H618):
- USB 2.0 EHCI controllers, each with an OHCI companion for full- and low-speed devices, in memory and named by the device tree (`generic-ehci`, `generic-ohci`, with their clocks, resets and PHY);
- a MUSB OTG port.

**Where it is needed:**
- **The boards:** a USB keyboard, a stick, a USB-UART adapter or the Quectel modem the handoff names for the Orange Pi Zero 3.
- **The PinePhone:** the EG25-G modem sits on the A64's EHCI.

## Plan

1. **The controllers by their nodes** ([100000-KRN-0171](../issues-done/100000-KRN-0171-platform-devices-from-the-device-tree.done)): EHCI first, for high-speed devices and hubs; OHCI for the full-speed devices on a root port (the CH340, keyboards). Their PHY and clocks as U-Boot left them, until the clock controller's service exists.
2. **The same `usb.wit` for the class drivers,** so that `usb_hid`, `usb_storage` and `usb_serial` do not change.
3. **Host tests** of the schedules (EHCI's queue heads, OHCI's endpoint descriptors) against a model. QEMU's `virt` takes `-device usb-ehci` on PCI, so the controller's logic is tested there too, before a board.

## Acceptance criteria

- **On a board:** a USB keyboard types at the shell, and a stick is read.
- **The configuration** is recorded: the board, the device, the port (MC-12.1).

## Progress (2026-11-29)

**Phase 1: the EHCI core, on the host and in QEMU.** Nothing of it has run on a board; the board criterion stays open.

**What was there.** `usb_host/src/ehci.rs` (211-DRV-0004, the Intel Mac's) already drives an EHCI controller as this issue's plan needs: the asynchronous schedule (control and bulk queue heads and qTDs), the periodic one (interrupt rings of qTDs, an isochronous stream of iTDs), split transactions behind a high-speed hub, root port reset, and `usb.wit` for `usb_hid` and `usb_storage` unchanged. It is written from the EHCI specification, with no third-party code.

**What was made** (branch `claude/100004-DRV-0067-ehci`):
- **The companion rule** (EHCI 1.0, 4.2.2), for the Allwinner SoCs' OHCI:
  - A controller with companions (HCSPARAMS N_CC) hands a root port to one by the port's owner bit:
    - a low-speed device, known by its line state (K) before any reset, unreset;
    - a full-speed device, whose port is not enabled after the reset.
  - The line: `[USB] EHCI n PORT p: A FULL-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER (PORTSC …)`.
  - A port the companion holds is left alone until its device is unplugged, when the port comes back by itself.
  - Without companions (Intel chipsets) it is as before: such a device is tried three times, then left until it is plugged in again.
- **`usb_host` serves EHCI alone**, with no xHCI: it used to end there. The Allwinner SoCs have no xHCI.
- **An EHCI from a device-tree node.** `usb_host` takes any registers and DMA region `init` puts in `mind::usb::EHCI`'s slots, a PCI BAR or a node's range alike. Only its first line read PCI configuration, which a node lacks; it now says `[USB] EHCI n: A PLATFORM NODE'S REGISTERS, NOT ON PCI`. No run has had a node there yet: `init` gives none (below).
- **CAPLENGTH** is read as a whole register, as some SoCs' buses take no byte reads there.
- **`usb_host/src/classes.rs`**: the interface record and the served classes, shared by `main.rs` and `ehci.rs`, so that the host test builds `ehci.rs` with the driver's very items.

**Where OHCI plugs in (phase 2).**
- **The hand-over.** It is the `Root::Full | Root::Low` arm of `ehci::Bus::scan`. After it the companion's own root port sees the connection.
- **On the Allwinner SoCs** each EHCI has one OHCI, with one port of the same number (N_PCC 1), 0x400 bytes after the EHCI's registers.
- **The new code.** An `ohci.rs` (the HCCA, endpoint descriptors, general and isochronous TDs) will have a bus of its own, as an EHCI bus has, behind the same `usb.wit` paths in `main.rs`.
- **Handles.** A handle's device byte has room for it: xHCI's take bytes below 0x40, and the two EHCI buses take 0x40 and 0x80 (each plus a device index), so 0xC0 is free.

**Tests.**
- **Host: `tests/usb_ehci_host.rs`**, in `scripts/host_tests.sh` by its name.
  - **What runs.** `ehci.rs` itself (with `classes.rs`, `iso_ring.rs` and libmind's `usb.rs`) against a model written from EHCI 1.0:
    - the registers;
    - root ports with power, reset, line state and the owner bit;
    - the asynchronous and periodic schedules walked in the region's memory: the overlay, its toggle kept or taken (DTC), NAK, stall, short packet and no answer;
    - model devices with their descriptors, address, configuration and data toggles.
  - **What the model notes.** Every rule the driver breaks:
    - a list that is not a ring through one H queue head;
    - a queue head on the wrong schedule;
    - an S-mask or a NAK reload where none belongs;
    - a toggle out of step;
    - a reset with the enable bit written as one, or of a low-speed device that has a companion;
    - a hand-over with no companion;
    - the doorbell rung with the schedule off;
    - memory outside the region.
  - **Six tests:**
    - the schedules as the controller starts;
    - a keyboard's set-up (the six requests in order), twelve reports through the ring of eight in order, none lost or doubled, and a SET_REPORT with data;
    - unplugging, which takes both queue heads off the schedules, with the doorbell;
    - a stick: 40 000 bytes out in three qTDs, then 512 more with the toggle carried over; 20 000 bytes in; a short packet; a stall (code 6) recovered after CLEAR_FEATURE; a device that only NAKs (code 0) and the queue head usable again;
    - the companion rule on a one-port controller with one companion, as on the Allwinner SoCs, and without one;
    - a region above 4 GiB, or across a 4 GiB line, refused for a 32-bit controller.
  - **The test was checked by breaking the driver.** Twelve faults were put into `ehci.rs` by hand, one at a time, and the tests caught each:
    - the toggle not kept;
    - no hand-over;
    - no doorbell;
    - an interrupt queue head on the asynchronous list;
    - a NAK reload on it;
    - no S-mask;
    - SETUP sent as DATA1;
    - a low-speed device reset;
    - a short packet ignored;
    - the reset written with the enable bit;
    - the status stage's PID wrong;
    - the unlink skipped.
  - The model is ours, not a controller (MC-12.2).
- **QEMU: the `ehci` suite**, now on aarch64 `virt` as well as x86 `pc,i8042=off`. It runs in CI's aarch64 group "programs, shell and four CPUs" (and `scripts/ci_local.sh`), and in the x86 group "keys, shell, tools" as before.
  - **On `usb-ehci`:** a high-speed keyboard types and takes its lights. A stick there (a model disk from `scripts/fat32.py`) is mounted by `vfs_server` as `models:` from USB, and two files, one of 768 KiB, read back with the host's SHA-256.
  - **On `ich9-usb-ehci1` with three UHCI companions:** a full-speed keyboard's root port is handed to the companion. The owner bit is set in PORTSC, and the port is neither reset again nor counted as failed. No UHCI driver takes the keyboard there.
  - **Where it ran:** QEMU 8.2.2 on LEG9, x86 and aarch64, both passed. These are QEMU's devices, not a board's (MC-12.1).
- **Run on LEG9** (`scripts/ci_local.sh`, QEMU 8.2.2), all passed:
  - `scripts/host_tests.sh` whole;
  - the x86 groups "keys, shell, tools", "services, storage, audio", "files and block writes" and "USB image";
  - the aarch64 group "programs, shell and four CPUs";
  - the `ehci` suite again on both architectures after the platform-node line.
  The groups that drive `usb_serial` (the link's and the cable's) were not run; their xHCI path is unchanged.

**Phase 2: the Allwinner glue, on a board.** What the boards' trees in `tests/data/fdt/` say, and what it needs.

**The nodes.**
- **The H5 (Orange Pi Zero Plus 2).** EHCI0 at 0x01C1A000 and OHCI0 at 0x01C1A400 are enabled, on PHY 0, which the MUSB OTG port (`dr_mode = "peripheral"`) shares. EHCI1–3 are disabled.
  - The board's only USB socket is that micro-USB OTG port. It is also the board's power input, and whether it gives VBUS out is to be seen.
  - Routing PHY 0 from the MUSB to HCI0 is the PHY's OTG setting (as Linux's `phy-sun4i-usb` does it; a cross-check, not a source).
  - The expansion header's USB ports would be EHCI2 and EHCI3 (disabled in the tree).
- **The H618 (Orange Pi Zero 3).** EHCI1 at 0x05200000 and OHCI1 at 0x05200400 are enabled, on PHY 1, with the PHY's `usb1_vbus-supply` regulator. That is the board's USB-A socket. EHCI0, 2 and 3 are disabled; the expansion board's ports would be among them.
- **The A64 (PinePhone).** EHCI0 at 0x01C1A000 and EHCI1 at 0x01C1B000 are enabled, each with its OHCI, at 0x01C1A400 and 0x01C1B400.
- **Compatible strings.** Each EHCI node's first string is the SoC's (`allwinner,sun8i-h3-ehci`, `allwinner,sun50i-h616-ehci`, `allwinner,sun50i-a64-ehci`), and `generic-ehci` comes second; each OHCI's likewise.
- **Coherency.** None of the trees marks a node `dma-coherent`.

**What KRN must give** (`init`, the kernel, the ABI; I change none of them):
1. **`init` starts `usb_host` without an xHCI:**
   - for a PCI EHCI alone (class 0C:03:20);
   - for the tree's enabled EHCI nodes, each with its OHCI. Its registers and a DMA region go in `mind::usb::EHCI`'s slots, as a PCI EHCI's do.
   - A platform node's record keeps its first compatible string only, so `init` must match the SoC strings above, or the record must keep `generic-ehci` too.
   - **A side effect.** The trial check in `tests/qemu_smoke.py` (`trial_check`) uses "USB on EHCI, which `usb_host` does not take without xHCI" as a disk with no driver. Once `init` starts `usb_host` for EHCI alone, that check needs another bus.
2. **The register page.** Each host controller's EHCI (offset 0), OHCI (0x400) and the USB PHY's `pmuN` registers (0x800, a range of the PHY node) share one 4 KiB page:
   - the H5's 0x01C1A000;
   - the H618's 0x05200000;
   - the A64's 0x01C1A000 and 0x01C1B000.

   Under 100000-KRN-0171's rule a page that enabled nodes share is lent to none. The page should be lent whole to `usb_host`, the one driver for it: EHCI, OHCI and the PHY's PMU bits for that port.
3. **DMA the controller sees.** The USB masters are not coherent with the CPU's caches (no `dma-coherent`), and the kernel maps DMA regions as normal write-back memory (`arch/aarch64/mmu.rs`, `ATTR_NORMAL`). Either is needed:
   - the regions mapped normal non-cacheable (MAIR attribute 2 exists and is unused);
   - or cache maintenance from EL0 (SCTLR_EL1.UCI), with `usb_host` cleaning and invalidating around each transfer.

   Without one of them the controller reads stale queue heads.
4. **A region below 4 GiB.** The Allwinner EHCI is expected to be a 32-bit controller (HCCPARAMS bit 0; to be read on the board). On a 4 GB H618 board RAM runs to 0x13FFFFFFF.
   - `ehci::Ehci::init` refuses a region above 4 GiB and says why (the host test shows it).
   - Where the kernel's arena lies decides whether this is met.
5. **Clocks, resets, the PHY and VBUS.** Whether U-Boot leaves them on is not known:
   - the cards' U-Boot starts USB: both boards' preboot ends in their own `usb start` (100004-MOB-0014);
   - its driver model may remove the USB devices at ExitBootServices, and with them their clocks and resets (as U-Boot's generic EHCI and OHCI drivers are understood to do; to be read on the board).

   **The first step on a board:** read the CCU's bus gates and resets of the controllers and the PHY after boot.
   - If they are off, the clock controller's service (100000, stage 2) must open them, or `init` once at boot for the enabled USB nodes. The CCU's page is shared with other nodes, so it is not `usb_host`'s.
   - The ids in the trees:
     - H5: clocks 0x21, 0x25 and 0x5C, PHY 0x58; resets 0x12 and 0x16, PHY 0.
     - H618: clocks 0x69, 0x6D and 0x62, PHY 0x63; resets 0x2B and 0x2F, PHY 0x27.
   - **VBUS.** The H618's USB-A socket's power may be a GPIO-switched regulator: also `init` or the pin controller's.
6. **No interrupt line is needed:** `usb_host` polls. The controllers' SPIs (H5 72–73, H618 28–29, A64 72–75) are beyond `PLATFORM_NODE_IRQ`'s lines 0–15 anyway.
7. **No new boot-image slot:** `usb_host.elf` is already in the aarch64 image.

**What is DRV's (mine) in phase 2:**
- `ohci.rs`;
- the PHY's PMU bits in the shared page (on the H616, its SIDDQ bit too), as Linux's driver is cross-checked;
- PHY 0's routing on the H5;
- the bulk IN polling of `usb.wit` 1.3 (a USB-serial converter's) on EHCI and OHCI. Today it is xHCI's only, and `idl/usb.wit` says so. A CH340 on a root port goes to the OHCI; behind a high-speed hub it is on EHCI.

**Risks.**
- **DMA coherency (3) and the clocks (5)** decide whether the first board run sees anything at all.
- **The H5 board** may have no usable host port without the expansion board.
- **The model and QEMU** both follow the specification. A controller that departs from it in a way neither shows is found only on the board.

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md), [100001](100001-telephony-sms-and-calls-through-the-modem.md), [164](../issues-done/164-usb-hid-keyboard-and-mouse.done).
