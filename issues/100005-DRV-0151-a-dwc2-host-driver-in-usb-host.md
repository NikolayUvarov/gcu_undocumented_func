# 100005-DRV-0151 — A DWC2 host controller driver in usb_host, for the POCO C40's one USB port

**Type:** driver · **Owner:** `DRV` (Claude session, for `MOB`) · **Priority:** P1 · **Status:** in progress (2026-12-13: the driver, its host tests, init's grant, the builds and the local CI on the branch, in the landing queue; not yet run on the phone, which needs the maintainer's hands) · **Blocked by:** the run on the phone (`MOB`, the maintainer's hands for the OTG adapter) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

MOB's request of 2026-12-12 (`DRV/2026-12-12T1213Z-MOB-poco-c40-usb-is-a-dwc2-host-driver-needed.md` on `internal-dev-messages`), for [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md).

- The POCO C40's SoC, the JLQ JR510, has one USB controller: a Synopsys DWC2 (HS OTG), `jlq,dwc2-usb` at 0x30740000, behind JLQ's UTMI PHY, on the phone's one USB-C port.
- `usb_host` drives xHCI (with a board's DWC3 in front), EHCI and OHCI. It has no driver for a DWC2, whose host side is a set of host channels, not a schedule in memory.
- The maintainer wants a USB keyboard and a mouse, through a USB-C OTG adapter, to work in MIND, so that he can start `wm` from the keyboard. The same path will later carry a modem and effector485's CH340 cable.

## Plan

1. **The driver** (`usb_host/src/dwc2.rs`):
   - It checks the window, GSNPSID (2.xx to 4.xx), internal DMA and a host-capable mode before any write, and refuses a DMA region above 4 GiB.
   - It forces host mode, waits for it, does the core soft reset (CSFTRST_DONE from 4.20a), and sets DMA with INCR4 bursts, the FIFOs, the PHY clock select, every channel halted and the port powered and out of the reset U-Boot's removal leaves.
   - It runs every transfer on channel 0 in buffer DMA mode, polled, one at a time: control, bulk and interrupt transfers, the data toggle carried from HCTSIZ.
   - Full- and low-speed devices behind a high-speed hub are reached by split transactions: a start, then completions until the translator has the answer. A periodic start goes in microframes 0-3.
   - Full- and low-speed devices on the root port need no split. A low-speed one has LSpdDev.
   - Interrupt IN endpoints, and full-speed bulk IN ones (a CH340's), are polled from `pump` at their interval. A NAK ends a poll; the core's own NAK retries on a bulk IN are cut after 2 ms.
   - The bus (devices, hubs, interfaces) follows `ehci.rs`'s.
2. **`main.rs`:** init's `jlq,dwc2-usb` (or `snps,dwc2`) argument puts the DWC2 in SLOT_DEV0 and SLOT_MEM in the first xHCI's place. Its devices have handle bytes from 0xF0, and the client requests go to it as they go to OHCI's buses (no isochronous stream).
3. **init** (100005-KRN-0361's USB point, made under its delegation to MOB):
   - The DWC2 is lent only when its node bears `mind,usb-host`, which our U-Boot adds when it has set the controller up for the host role. U-Boot marks the node okay on every boot, and a read of a gated core may hang the bus (`mind_usb.c`).
   - It is halted by its soft reset before it is lent and when `usb_host` stops.
   - SLOT_DEV0 is its one range, SLOT_MEM a 128 KiB DMA region below 4 GiB, with no interrupt.
4. **U-Boot's mark** (MOB, on the 100005-MOB-0031 branch's U-Boot): `ft_board_setup` adds `mind,usb-host` when the DWC2's clock and resets are on and the PHY's VBUS-valid override is off, as `mind_usb phy host` leaves them.
5. **The phone:** U-Boot's `--usbhost` alone first (`usb tree` on the screen), then MIND with this driver. The acceptance is a USB keyboard typing in MIND's shell, and a mouse moving.

## Acceptance criteria

- [x] Host tests against a register model of the core (`tests/usb_dwc2_host.rs`): set-up from what U-Boot leaves, refusals with nothing written, a low-speed keyboard on the port, a full-speed stick's bulk data with its toggles and a stall, a timeout that halts the channel, a CH340's polled bulk IN, a keyboard and a mouse behind a high-speed hub by split transactions with their start-splits in microframes 0-3, and a core of narrow transfer sizes.
- [x] init's host tests (`tests/jr510_nodes_host.rs`): the DWC2 is ready only with U-Boot's mark, and its halt writes nothing to a core that does not read as a DWC2.
- [x] `usb_host` and `init` build for x86_64 and aarch64.
- [x] The QEMU suites that run `usb_host` (x86 `usb`, `ehci`, `ohci`, `usbaudio`, `usbload`; aarch64 `usb`, `ehci`, `ohci`, `devicetree`) unchanged: LEG9's `scripts/ci_local.sh`, 2026-12-13, on 51f0c5690 (`main` merged): build x86 and aarch64, host tests, x86 keys/shell/tools and services/storage/audio, aarch64 programs/shell/four CPUs and the board under U-Boot, all PASS.
- [ ] On the phone, with U-Boot's and MIND's build IDs: U-Boot's `usb tree` shows the adapter's devices; MIND's log shows the DWC2 set up and the devices enumerated.
- [ ] On the phone: a USB keyboard types in MIND's shell, and a mouse moves.

## Related

- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md): the phone's test cycle; its USB progress (2026-12-12) names the controller, the PHY and the boost.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): init's nodes and grants for the phone.
- 205-DRV-0136: the A733's DWC3 in front of xHCI, which does not apply here.
- `usb_host/src/ehci.rs`, `usb_host/src/ohci.rs`: the buses this one follows.

## Progress (2026-12-13)

- `dwc2.rs` takes a high-speed OUT packet answered with NYET as progress (c57b76638); the model's case fails without it.
- The local CI groups above pass on LEG9.
- The phone run is prepared, not run: U-Boot with MOB-0040's mark (`u-boot.bin` c2974c4a…6550), `run-on-phone.sh --usbhost --swap`, and an autorun that prints the USB lines and then leaves the shell to the USB keyboard. The maintainer's steps are in `~/.local/share/mind-bench/asks/poco-usb-2026-12-13T1213Z.md` on LEG9.
