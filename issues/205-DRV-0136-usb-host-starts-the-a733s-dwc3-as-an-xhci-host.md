# 205-DRV-0136 — `usb_host` starts the A733's DWC3 as an xHCI host, for Effector's cable

**Type:** driver (`usb_host`) · **Owner:** `DRV`: the code is this Claude session's, on `claude/205-DRV-0136-a733-dwc3-host`; the board run is MOB / Codex's, with 205-KRN-0343 (the maintainer's priority, 2026-12-10) · **Priority:** P0 · **Status:** open (2026-12-10); every criterion met (2026-12-10), closed once its branch is in `main` · **Blocked by:** [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md) (init's grants from the tree) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-6.1, MC-12.1

## Problem

The maintainer wants the Orange Pi 4 Pro's (A733) USB working first, so that Effector's cable can debug the board ([205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)). The cable (CH340 `1a86:7523`) sits on the SoC's DWC3, an xHCI at 0x06a00000 (1 MiB) with the DWC3's globals at +0xC100. `usb_host` drives an xHCI today only as PCI gives it, with the controller already in host mode. A DWC3 must first be put in host mode and its PHY set up. KRN's request: `DRV/2026-12-10T1752Z-KRN-a733-usb-host-the-maintainers-priority.md` on `internal-dev-messages`.

## The slot contract with init (205-KRN-0343)

The first xHCI's slots, as on PCI, so the rest of `usb_host` is unchanged:
- **`SLOT_DEV0`:** the DWC3 node's register range as one MMIO capability. The xHCI's capability registers are at offset 0 and the DWC3's globals at +0xC100, inside the same range.
- **`SLOT_MEM`:** the xHCI's DMA region, as for a PCI xHCI. Below 4 GiB unless the controller reports 64-bit addressing (HCCPARAMS1.AC64).
- **No interrupt slot:** `usb_host` polls its controllers. If the board shows a need, that is a change of its own.
- **The arguments:** the node's compatible, `snps,dwc3`, and its parent's (`allwinner,sunxi-plat-dwc3`). Only with those does `usb_host` run the DWC3's host-mode start. A PCI xHCI gives no such word, and its path stays as it is.
- **Clocks, resets, PHY and power outside the range:** init's, as narrow as the firmware leaves them needing (KRN-0343 step 2). The driver writes only inside its own range.

## Plan

1. **Host mode** when the arguments name `snps,dwc3`, before `Xhci::init`. GCTL at +0xC110 gets PRTCAPDIR = host, after a core soft reset if the firmware left the core in device mode. Then the USB2 and USB3 PHY configuration words at +0xC200 and +0xC2C0, as Linux's `dwc3` core does for this IP. Each value is checked against Linux v7.0's `drivers/usb/dwc3/` and the board's own reading of what the firmware left.
2. **Then the xHCI** is driven as now. A line names what the firmware left: GCTL, GSNPSID and the PHY words, read before any write.
3. **Host tests** on a register model: host mode set before `Xhci::init`; no write without `snps,dwc3`; a core left in device mode reset first; the PCI path unchanged.
4. **The x86 path is shared:** the x86 groups with the usb suites ("x86: USB image", and the usb, ehci and ohci suites) pass before landing. The Ryzen, the DEXP and the MacBook use the same `usb_host`.

## Acceptance criteria

- [x] Host tests as in step 3; each fails when its line of the change is undone.
- [x] The x86 usb suites pass unchanged.
- [x] On the Orange Pi 4 Pro (MC-12.1): the DWC3 in host mode, its ports listed, and the CH340 enumerated. Then Effector's cable answers `hello` through it. Met in MOB's run on image 6095805fe with this branch's 1ccbecd21 (see Progress).

## Progress (2026-12-10): the code, on `claude/205-DRV-0136-a733-dwc3-host`

**What it does.** `usb_host/src/dwc3.rs`, free of `mind` over a small `Registers` trait, runs before `Xhci::init` only for the first xHCI, only when the arguments hold the word `snps,dwc3` and the slot has no PCI configuration. Otherwise nothing in the window is read or written and the PCI path is as before.

**The argument words it reads:**
- `snps,dwc3` (required);
- `maximum-speed=high-speed` or `maximum-speed=full-speed` (optional): init gives it from the node's `maximum-speed`, for a core held to USB 2.0;
- any other word is ignored, the parent's `allwinner,sunxi-plat-dwc3` among them. The steps are those of Linux v7.0's `drivers/usb/dwc3/core.c` at a host's probe, in its order:
1. **What the firmware left**, read before any write and said in one line: GSNPSID, VER_NUMBER (DWC_usb31 and later), GCTL with its direction, GSTS, GUCTL1, GUSB2PHYCFG(0), GUSB3PIPECTL(0), GHWPARAMS0, 1 and 3. A window without the globals, a GSNPSID with no DWC3 ID (a clock, reset or power still off) or a device-only core: a line, nothing written, the xHCI not started.
2. **The PHY words** (`dwc3_ss_phy_setup`, `dwc3_hs_phy_setup`): GUSB3PIPECTL's UX_EXIT_PX and suspend enable, and GUSB2PHYCFG's suspend enable, cleared. Every other bit stays as the firmware left it: Linux changes those only for the board tree's quirks. Port 0 of each on a dual-role core; on a host-only core, each port the xHCI's Supported Protocol capabilities list (`dwc3_get_num_ports`).
3. **A core soft reset** (`dwc3_core_soft_reset`) when the firmware did not leave a host: DCTL.CSFTRST with run/stop and the link state request off, waited for at most 250 ms, then 50 ms more on DWC_usb31 1.80a and earlier. A reset that does not end: a line, nothing more written, the xHCI not started.
4. **GCTL** (`dwc3_core_setup_global_control`): scale-down and scrambling off, clock gating by the IP's revision as Linux sets it, U2RSTECN before DWC_usb3 1.90a. RAMCLKSEL stays as the firmware left it, as in Linux.
   - **The USB 2.0-only route** (`dwc3_core_init`, from DWC_usb3 2.90a). GUCTL1.DEV_FORCE_20_CLK_FOR_30_CLK runs the USB 3 logic on the USB 2.0 clock, so the PIPE clock may stay off. It is set exactly when the node is held to USB 2.0, and cleared otherwise, as Linux sets it from `maximum-speed`. Earlier revisions and DWC_usb31 are left alone, as in Linux.
   - **DWC_usb31 1.70a to 1.80a:** GUCTL3's USB 2.0 internal retry off, so a NAKing bulk endpoint (the CH340's) does not block the others.
   - Then **host mode**: PRTCAPDIR = 1 (`dwc3_set_prtcap`).
5. **GSTS's current mode** waited for at most 50 ms and said. Linux does not wait for it, so the xHCI starts all the same.
6. **The xHCI** as before, with two differences on a DWC3 only. A PCI xHCI's writes and lines are unchanged.
   - ERSTBA's high half is written before its low one. Linux sets XHCI_WRITE_64_HI_LO for every DWC3 (`host.c`), because the controller fetches the segment table when the low half is written.
   - A reset or a run that does not end in its 30 s says so: `DWC3'S XHCI: ITS RESET DID NOT END` or `IT DID NOT RUN`.

Left out, as not needed to start the host: Linux's GUID write, GBLHIBERNATIONEN, the power-down scale, frame length and reference clock period, which need the board tree's clocks, the event buffers and GUCTL1/GUCTL2 bits, which are device mode's, and the suspend enables set again after the start (`dwc3_xhci_plat_start`). The PHYs stay awake, as with Linux's `snps,dis_u2_susphy_quirk` and `snps,dis_u3_susphy_quirk`, so those need no word. The clocks, resets, PHYs and VBUS outside the range are init's (205-KRN-0343).

**Tests.** `tests/usb_dwc3_host.rs`, on a model of the globals (MC-12.2: a model, not a proof). Each was checked to fail when its line is undone:
- no read or write without the word (`named` and `before_xhci`);
- host mode set before the xHCI starts;
- a core left in device or OTG mode soft-reset first, one left a host not;
- a reset that never ends gives up in 250 ms with a line;
- GUCTL1's USB 2.0 clock for the USB 3 logic set before host mode exactly when the node is held to USB 2.0, and only from DWC_usb3 2.90a;
- the PHY words and GCTL as Linux sets them, by revision;
- a host-only core's ports;
- the refusals write nothing.

**Run on LEG9 at `d0dc3bdb1`** (`scripts/ci_local.sh`, logs in `~/.local/share/mind-bench/logs-2026-12-10/205-DRV-0136-d0dc3bdb1`). Evidence for those configurations only (MC-12.1).
- **PASS:**
  - build (x86);
  - build (x86 test programs);
  - x86: services, storage, audio (usbaudio, usbload);
  - x86: keys, shell, tools (usb, ehci, ohci);
  - x86: USB image;
  - build (aarch64);
  - aarch64: USB image;
  - aarch64: programs, shell and four CPUs (usb, ehci, ohci).
- **Host tests:** every step of `scripts/host_tests.sh` passed except the OpenSSH client's `ssh/tests/openssh.rs`.
  - Its four failures are this machine's: its `~/.bashrc` prints `running .bashrc` into every command OpenSSH's server runs, and the tests read that text as the command's output.
  - The `ssh` crate is not touched here.
  - The steps after it, which `set -e` had stopped, were run by hand and passed.
- **The x86 usb suites pass unchanged;** the Orange Pi 4 Pro's run is MOB's.

**What the firmware must leave running for it:**
- the core's bus clock and reset, so that GSNPSID reads. A read with them off may fault, which no deadline bounds;
- the USB 2.0 PHY, powered, clocked and out of reset;
- VBUS on the cable's port;
- the USB3 combo PHY and its PIPE clock only without `maximum-speed=high-speed`, or on a core before DWC_usb3 2.90a.

The core is best left in host mode: then no soft reset is needed, and that reset is the one that may need every PHY's clock.

**What the board run must show** (MOB / Codex, with 205-KRN-0343's grants and the arguments `snps,dwc3 allwinner,sunxi-plat-dwc3`, and `maximum-speed=high-speed` if the node has it):
1. `[USB] DWC3: AS THE FIRMWARE LEFT IT: GSNPSID …`, with a DWC3 ID;
2. `[USB] DWC3: HOST MODE: GCTL …` ending in `GSTS SHOWS HOST AFTER … US`;
3. `[USB] XHCI: n PORTS, m SLOTS` and each port's PORTSC;
4. on plugging the cable, `[USB] 1A86:7523 ON PORT …`;
5. then the cable's `hello` through `usb_serial` and `link`.

If the first line shows GSNPSID without a DWC3 ID, the core's clock, reset or power is still off: that is init's side.

## Progress (2026-12-10): the board run (MOB / Codex)

**The run.** MOB's record is `ALL/2026-12-10T2030Z-MOB-a733-physical-usb-reconnect-and-console-stability.md` on `internal-dev-messages`, with its logs in `/tmp/mind-a733-native-usb-observation-1` to `-3` on the maintainer's host. Its configuration (MC-12.1):
- image 6095805fe, which holds this branch's 1ccbecd21 and init's `maximum-speed` word (205-KRN-0343);
- kernel SHA-256 9a4a8139…;
- firmware 7db98d4e…, MOB's variant, which keeps the DWC3's clocks and PHY.

**What the board's log shows:**
- `GSNPSID 33313130, VERSION 3230302A`: a DWC_usb31 2.00a, left in host mode (`GCTL 30C11004`), so there was no soft reset;
- `HOST MODE: GCTL 30C11005`: DSBLCLKGTNG set by the 2.00a workaround, as Linux's `dwc3_core_setup_global_control` sets it;
- GUCTL1 `81001988`, untouched (DWC_usb31);
- `[USB] XHCI: 2 PORTS, 16 SLOTS`;
- `[USB] 1A86:7523 ON PORT 1 (FULL SPEED)`;
- then `hello`, the shell, a `usb_host` replacement and a physical replug, and 60 of 60 requests over 94 s.

**What changed after the run.** The board's log keeps 200 bytes of a line, which cut the first and the host-mode lines: GHWPARAMS1 and 3, the node's speed and GSTS's outcome were lost. d9cc94958 splits each into two lines under 200 bytes, and the host tests now require that. It changes only those lines, and the board has not run it.

## Related

- [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md): init's side.
- [100004-DRV-0067](100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md): the earlier boards' platform EHCI and OHCI in `usb_host`.
