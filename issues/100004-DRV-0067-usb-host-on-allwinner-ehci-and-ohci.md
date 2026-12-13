# 100004-DRV-0067 — `usb_host` on the Allwinner EHCI and OHCI in memory

**Type:** driver · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (2026-12-13: on the Zero 3 a stick read at high speed on exact main 7ffb81e37; a keyboard typed at the shell on a branch build, to repeat on main) · **Blocked by:** [100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done) or [0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md); [100001](100001-telephony-sms-and-calls-through-the-modem.md) (the PinePhone's modem is on USB) · **Constitution:** MC-1.5, MC-2.3, MC-12.1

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

## Progress (2026-11-29, phase 2: OHCI)

**What was made** (branch `claude/100004-DRV-0067-ohci`, from phase 1's branch with `main` and KRN's `claude/100004-KRN-0302-the-boards-ehci` merged in, for ABI 41 and `init`'s grant of the EHCI node):
- **`usb_host/src/ohci.rs`**, written from the OpenHCI specification 1.0a, with no third-party code:
  - the controller taken from the firmware (an SMM driver asked to let go), reset, and run within 2 ms of the reset;
  - the HCCA; endpoint descriptors on the control, bulk and periodic lists, every frame visiting each interrupt ED;
  - general TDs queued behind each ED's dummy tail. A TD counts as retired when the ED's head has moved past it, not by its condition code, which the controller also writes on a lost packet it tries again;
  - a retired TD is not handed out again for two frames, as the controller links it into its done queue after it moves the head;
  - control transfers, bulk (8 KiB a TD from a page's start, the toggle carried by the ED), interrupt IN rings, and a USB-serial converter's or a Bluetooth controller's bulk IN polled by the same ring (usb.wit 1.3), losing nothing: with the queue full the device is NAKed;
  - a halt and a timeout recovered with the toggle right;
  - an ED removed after a frame with the lists stopped and the controller's current ED moved off it;
  - root ports written with actions only, as a read status written back would disable the port;
  - full-speed hubs behind the root ports.
- **`main.rs`:** an OHCI bus beside the EHCI ones, behind the same `usb.wit` (`usb_hid`, `usb_storage`, `usb_serial` unchanged); handles 0xC0 + 0x20 × bus + device.
  - **The companion.** On a board's EHCI node with a companion (N_CC), the OHCI is 0x400 into the page `init` lends whole (100004-KRN-0303). Its 96 KiB come from the end of the EHCI's DMA region (`Ehci::lend_tail`); the isochronous stream keeps the rest (672 of 768 KiB).
  - **On its own.** An OHCI `init` grants in `mind::usb::OHCI`'s slots (13, 14; a PCI OHCI) is driven the same way. `init` does not fill them yet (below).
  - **The start lines** show both controllers as the firmware left them.
- **`classes::barrier`:** `DSB SY` on aarch64 before a controller is told of new descriptors, as the boards' DMA is uncached and not coherent (100004-KRN-0304); EHCI uses it too.
- **`idl/usb.wit`:** its comments name OHCI beside xHCI for the bulk IN polling (the interface and its version are unchanged; the generated file regenerated).

**On the board: the Orange Pi Zero 3** (H618, 2 GiB), on COM3 through its FTDI adapter on LEG9. The configuration:
- the card written with `fast-test` d764b730f (`--mmc-write`);
- `usb_host` replaced over the link (`mindlink replace`, until the next boot) by this branch's aarch64 builds, the last of e7096fc2a's code (`usb_host-ohci-4.elf`, SHA-256 21b57263…), the one left running;
- the maintainer's wireless keyboard and mouse dongle, a Logitech receiver, 046D:C534, in the board's USB-A socket (EHCI1/OHCI1, PHY 1).

What the log shows (`/home/un/.local/share/mind-bench/logs-2026-11-29/z3-ohci-2.log` on LEG9):
- **OHCI1 is reachable in the lent page:** `HCREVISION 00000010`. Its clocks and reset are on as U-Boot left them; nothing had to be opened.
- **The firmware's state:** `HCCONTROL 0000008F`, `HCHCCA BBF31F00`. U-Boot left the OHCI running, with its periodic and isochronous lists on and its HCCA in its own memory (below, for KRN).
- **The PHY:** its PMU at 0x800 reads `00000701` (the ULPI bypass and the AHB bursts on), 0x810 `00000000` (SIDDQ off). `usb_host` writes neither.
- **The root hub:** `HCRHDESCRIPTORA 02001201`: one port, no power switching, no over-current protection.
- **The hand-over:** EHCI hands the dongle's port over (`PORTSC 00003002`), and OHCI's port 1 sees it (`HCRHPORTSTATUS 00000101`).
- **The device:** `[USB] OHCI 0 046D:C534 ADDRESS 1 (FULL SPEED), 2 INTERFACES`:
  - interface 0: HID boot keyboard, endpoint 81, 8 bytes, every 8 ms;
  - interface 1: HID mouse, endpoint 82, 20 bytes, every 2 ms.
- **`usb_hid`** claimed both: `046D:C534 KEYBOARD`, and the mouse with its 177-byte report descriptor (report ID 2, 12-bit X and Y). Both interrupt endpoints are polled (`POLLED (PACKET 8 …)`, `POLLED (PACKET 20 …)`).
- **Control transfers, IN and OUT,** went through: the descriptors, and the keyboard's lights (`LOCK LIGHTS: … (REPORT 00)`, a SET_REPORT with a data stage). The mouse interface stalls SET_IDLE (completion 6), which `usb_hid` ignores.
- **Interrupt reports, seen with a scratch build** (never committed; `z3-ohci-scratch-hidpp.log`). That build sent the receiver three of Logitech's register reads, as output reports (SET_REPORT, report 0x10) to interface 1. The receiver answered each within 10 ms on endpoint 82, through the OHCI's periodic list:
  - `[10, FF, 81, 02, 00, 02, 17]`: two paired devices connected;
  - `[10, FF, 81, 00, 00, 00, 00]`;
  - an error answer for the third, as expected.

  Each is 7 bytes of the 20 its TD held: a short packet, its length read from the TD's buffer pointer. `usb_hid` got each through `reports` (`[USB_HID] 046D:C534 REPORT [10, FF, 81, 02, 00, 02, 17]`), so DMA works both ways through the uncached region.
- **Not seen yet:** a key or a mouse report, which comes only when a key is pressed or the mouse moves. That needs the maintainer's hands. The criterion "a USB keyboard types at the shell" stays open until then.

**Tests.**
- **Host: `tests/usb_ohci_host.rs`**, in `scripts/host_tests.sh` by its name. It runs `ohci.rs` itself against a model written from OHCI 1.0a:
  - its registers 0x400 into a window;
  - the root hub's ports, powered globally or each by its own switch;
  - the HCCA and the lists walked every frame in the region's memory, the control and bulk lists only while filled (CLF, BLF);
  - TDs written back after each packet and retired into a done queue a frame late;
  - lost packets counted and tried again;
  - model devices with toggles, NAKs and stalls.

  **What the model notes:** every rule the driver breaks:
  - a port's enable cleared by a written-back status;
  - a TD past two pages;
  - a toggle out of step, or a setup packet as DATA1;
  - an ED taken off a running list without its skip bit, or a list's current ED no longer on it;
  - a controller run without the software reset, or later than 2 ms after it;
  - FI loaded without FIT toggled;
  - memory outside the region.

  **Ten tests:**
  - the controller taken from the firmware as U-Boot leaves it, and from an SMM driver;
  - a keyboard's set-up (the six requests in order), 12 reports through the ring of eight and then 300 more in order, none lost or doubled, SET_REPORT with data, unplugging with both EDs off their lists, plugging in again;
  - a low-speed mouse whose reports are shorter than its packets;
  - 20-byte reports in three packets;
  - a full-speed stick: 40 000 bytes out in five TDs, 20 000 in, a short packet, a stall recovered, a device that sends three packets and then only NAKs;
  - lost packets, on bulk and interrupt endpoints;
  - a control request that is never answered, then the next one;
  - a converter's bulk IN, 1000 bytes in order through a queue that fills;
  - a region above 4 GiB, too small, and registers that are no OHCI's, refused.

  **The test was checked by breaking the driver.** 26 faults were put into `ohci.rs` by hand, one at a time, and the tests caught each:
  - the port status written back;
  - CLF, or BLF, not set, also for a polled bulk ED;
  - SETUP with the ED's toggle, or the data stage as DATA0;
  - the status stage's PID wrong;
  - no rounding on bulk IN;
  - no low-speed bit, or the speed read without LSDA;
  - the halt left set, or the toggle lost after a timeout;
  - no quarantine of retired TDs;
  - the lists left on while an ED is removed, the current ED not moved off it, or no skip bit;
  - FIT not toggled, or no reset before running;
  - TDs past two pages;
  - the residue ignored;
  - the ports, or the global power, not switched on;
  - retirement read from the condition code, in the ring or in a transfer;
  - a full lossless queue dropping data;
  - the HCCA's interrupt lists not written.

  The model is ours, not a controller (MC-12.2).
- **`tests/usb_ehci_host.rs`:** the region's tail lent to the companion, and a second loan refused.
- **QEMU: the `ohci` suite** (`tests/qemu_smoke.py --suites ohci`).
  - **On `pci-ohci` on its own:** a full-speed keyboard types and takes its lights, and a full-speed stick is mounted as `models:` from USB, its files read back with the host's SHA-256.
  - **On `pci-ohci` as `ich9-usb-ehci1`'s companion:** EHCI hands a full-speed keyboard over, and it types on the OHCI.
  - **It needs `init` to grant a PCI OHCI,** which only KRN can give (below), so it is in no CI group yet.
  - **Where it ran:** on LEG9 with QEMU 8.2.2, in a scratch tree of this branch with that grant added to `init`. That tree was never committed; its patch is the one given to KRN.
    - x86 `pc,i8042=off`: passed, at 4ac898d0d, 3afb72cdf and, after the stack fix below, d9d544d21;
    - aarch64 `virt`: passed, at 3afb72cdf.
- **A fault the groups found, fixed.** `usbaudio` (x86 "services, storage, audio") failed at first: `usb_host` faulted (vector 14) as `audio_gw` selected a USB audio device's streaming setting on xHCI.
  - **The cause:** the OHCI buses' set-up had grown `main`'s frame from 47 960 to 51 784 bytes of the 64 KiB stack, and that selection's path needs about 14 KiB on top of it.
  - **It was close before:** 61 656 bytes deep on that path.
  - **The fix (e7096fc2a):** each controller is set up, and an xHCI set up again after an error, by a function of its own that is never inlined. `main`'s frame is now 2 680 bytes (`-Z emit-stack-sizes`), and the request path's deepest is about 17 KiB.
  - `usbaudio` passed after it, and the board's run above uses it.
- **Run on LEG9** (`scripts/ci_local.sh`, QEMU 8.2.2), all passed:
  - `scripts/host_tests.sh` whole, with the OpenSSH server, at 618a646b4 (the stack fix changes no host-tested file);
  - at e7096fc2a (the fix) and d9d544d21 (its note, text only), with the fixtures built from the fix:
    - the x86 groups "keys, shell, tools" (`usb`, `ehci` and KRN's EHCI-alone check among them), "services, storage, audio" (`usbaudio`, `usbload`, `link`), "USB image" and "the cable with no words";
    - the aarch64 group "programs, shell and four CPUs" (`usb`, `ehci`).

**What KRN must still give:**
1. **A PCI OHCI for `usb_host`** (class 0C:03:10), for the QEMU suite and for PCs with OHCI:
   - BAR0 and a DMA region of `mind::usb::OHCI_DMA_BYTES` (96 KiB, below 4 GiB) in `mind::usb::OHCI`'s slots (13, 14, proposed: free in `usb_host`'s table);
   - `usb_host` started when there is one, as for an EHCI alone.

   The scratch patch, which passed the suite:
   - in `init/src/main.rs`'s `usb_host` arm, `&& platform::find_device(0x0C_03_10, 0xFF_FF_FF, 0).is_err()` added to the start condition;
   - after the EHCI node loop, a loop over `mind::usb::OHCI` that grants `find_device(0x0C_03_10, 0xFF_FF_FF, nth)`'s BAR0 by `Self::bar` and `platform::cap(PLATFORM_DMA, mind::usb::OHCI_DMA_BYTES, 0)`.

   Then `ohci` goes into the groups beside `ehci`.
2. **The firmware's USB controllers still running at the handoff.**
   - **What was seen.** U-Boot leaves OHCI1 operational (`HCCONTROL 0000008F`). Its HCCA, at 0xBBF31F00, lies in U-Boot's own memory: U-Boot hands that to the OS as boot-services memory, and the kernel takes it into its frame pool since 100004-KRN-0301. The controller writes its frame number there every millisecond, and writes back whatever its lists hold.
   - **Until when.** `usb_host` resets the controller when it starts. A build without this OHCI driver (today's `fast-test`) never does, for as long as the board runs.
   - **The EHCI.** U-Boot's EHCI is likely left running as well. That was not seen: the boot image's `usb_host` resets it first.
   - **Not checked:** whether that page is in the map the kernel reads (the log does not list the ranges).
   - **What `usb_stop` would cost.** U-Boot's `usb stop` would stop both controllers, but its drivers then switch off their clocks and assert their resets, and `usb_host` could no longer reach them.
   - **Proposed:** the kernel stops the tree's enabled EHCI and OHCI nodes before the boot-services memory joins the pool (USBCMD's run bit, then HCRESET; HcCommandStatus.HCR). That takes no clock. Or such pages are kept out until `usb_host` has started.

## Progress (2026-11-30, the board's own card)

**The card:** written by the maintainer from `fast-test` 9ec691a06 (with `--slots --link-dev --mmc-write --effector-from …`), so the card's own `usb_host` has OHCI and nothing was replaced. It is a `fast-test` card, not evidence for `main`.

- **The firmware's controllers are stopped first** (100004-KRN-0307, item 2 above):
  - `THE FIRMWARE LEFT THE EHCI AT 0x5200000 RUNNING: HALTED`;
  - `THE FIRMWARE LEFT THE OHCI AT 0x5200400 RUNNING (HCCA AT 0xbbf31f00): PUT IN USBRESET`;
  - `usb_host` then reads `HCCONTROL 00000003`.
- **At boot** the dongle (046D:C534) was set up on OHCI1 as before, both interfaces polled.
- **With the maintainer's keys and mouse** (2026-11-30):
  ```
  163.520 usb_host: [USB] OHCI ENDPOINT DESCRIPTOR 4: FIRST REPORT (8 BYTES)
  166.100 usb_host: [USB] OHCI ENDPOINT DESCRIPTOR 5: FIRST REPORT (8 BYTES)
  166.100 usb_hid: [USB_HID] 046D:C534 REPORT [02, 01, 00, 00, 00, 00, 00, 00]
  166.230 usb_hid: [USB_HID] 046D:C534 REPORT [02, 00, 00, 00, 00, 00, 00, 00]
  166.310 usb_hid: [USB_HID] 046D:C534 REPORT [02, 01, 00, 00, 00, 00, 00, 00]
  ```
  - Descriptor 4 is the keyboard's endpoint 81, and descriptor 5 the mouse's endpoint 82.
  - `usb_hid` logs a pointer's first three reports only, here button 1 pressed, released and pressed. It never logs a keyboard's keys.
- **Not shown:**
  - a key reaching the shell: the board has no screen, and its shell's console is the link;
  - a high-speed device or a stick on EHCI1;
  - the H5's port.
- **KRN's two items** (above) are done: the PCI OHCI grant as 100004-KRN-0308, with `ohci` in two CI groups; the firmware's controllers stopped as 100004-KRN-0307. Both are in `main` since round 193.

## Progress — 2026-12-13: a keyboard typed, a stick read (MOB)

The maintainer plugged a wired keyboard and then a stick into the Zero 3's USB-A socket (EHCI1/OHCI1).
- **The keyboard**, on release 202612080506 (`codex/100004-DRV-0125-h5-tearing` 3d5312f92, which is **not** in `main`; its `usb_host` and `usb_hid` differ from main's): `EHCI 0 PORT 1: A LOW-SPEED DEVICE, HANDED TO THE COMPANION CONTROLLER`, `OHCI 0 17EF:60A1 ADDRESS 1 (LOW SPEED), 2 INTERFACES`, `[USB_HID] 17EF:60A1 KEYBOARD`, `FIRST REPORT (8 BYTES)`; the screen (Effector screenshot `20261213065005.730986741_001114`) then showed `MIND> hello` and `ERROR: UNKNOWN COMMAND`: the keys reached the shell. On unplugging, `INTERRUPT TRANSFER FAILED (CONDITION CODE 5)`, `DEVICE GONE`, `DISCONNECTED`.
- **The stick** (8564:1000, a Transcend JetFlash), on the same branch build: `8564:1000 ADDRESS 1 (HIGH SPEED)` after two failed GET_DESCRIPTOR tries (completion 4, then 0), and nothing after it: no interface, no `usb_storage` line in five minutes.
- **On release **202612130657**, exact `main` **7ffb81e37** (built on LEG9 from `claude/100004-MOB-zero3-devices` at that commit), Effector operation `20261213065834.711858282_001120` (slot A confirmed, B fallback); boot log collected by Effector (33848 bytes, SHA-256 `27735e305a6a83fac55b97f1bdd9905d0f0f160c7d48ea19bc0ae994e2611204`); the maintainer's Orange Pi Zero 3, its card, U-Boot SPL/U-Boot 2026.10 and TF-A BL31 v2.15.0 by the console's banner**, with the stick left in from power-on of the release: `EHCI 0 8564:1000 ADDRESS 1 (HIGH SPEED)` at 6.057 s, `[USB] MASS STORAGE: 30531584 SECTORS, 8564:1000`, its MBR read (3 partitions, BE1AFDFA: a MIND image), its windows set for `vfs_server`. The boot volume stayed the card's (`THE BOOT VOLUME: MBR DISK BE1AFDFA, PARTITION 1 AT LBA 8192`, the card's offset), though both disks carry the same MBR signature.

**Left:** the keyboard typed on `main` (asked of the maintainer again, 2026-12-13); then the criteria are met. The stick's failure on the branch build is that build's, not main's; it is recorded, not chased.

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md), [100001](100001-telephony-sms-and-calls-through-the-modem.md), [164](../issues-done/164-usb-hid-keyboard-and-mouse.done).
