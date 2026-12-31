# Requests for the drivers track (DRV), not numbered yet

**Owner:** drivers track (the assessing session, `claude/ASR-DRV`, TRACKS 1.5) · **Status:** (2026-12-14) review pending for 213-DRV-0104. POCO OTG input follow-up under DRV-0151 (2026-12-16). Waiting for numbering: a card's status after a write (STO's, 2026-12-30, P1), H5 EC25 command interface (MOB, 2026-12-29), `nvme` disabling its controller before it masters (KRN's, 2026-12-25), capture only with a badge (APP's, 2026-12-21), POCO power review, Ryzen PHY restart, firmware-screen presence and digital audio, A733 CH340 bulk transfers over EHCI, thermal sensing, cameras, audio, graphics and header buses. Round 228 landed the EHCI checks (205-DRV-0138, board checks partial) and the primary NVMe read-only argument (205-DRV-0137). numbered and delegated to MOB / Codex, kept until they land: 178-DRV-0139, 205-DRV-0140 to 0143; done and removed: `virtio_input`'s name (000-DRV-0135, round 209), the A733's DWC3 (205-DRV-0136, round 220)

The drivers track numbers its own tasks (`NNN-DRV-MMMM`), so requests from other tracks wait here. It turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below the list.

**What the requests became:**
- **Earlier:**
  - transfers to a gone device: [211-DRV-0021](211-DRV-0021-a-gone-device-fails-at-once.md) (2026-10-09);
  - OFDM named in `idl/wlanhw.wit` 1.1: plan item 2 of [550-DRV-0029](550-DRV-0029-bcm4331-receives-ofdm.md) (2026-10-14);
  - BCM4331's transmit status checking its deadline on every path: [550-DRV-0027](550-DRV-0027-bcm4331-frame-service.md) (2026-10-20).
- **2026-11-09:**
  - a block client bounded to a range: [307-DRV-0054](../issues-done/307-DRV-0054-a-block-client-bounded-to-a-window.done), made by STO;
  - what a flush reaches: [307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md);
  - the MacBook Pro's speakers, 551's step 2: [551-DRV-0056](551-DRV-0056-the-macbook-pros-jack-and-internal-microphone.md);
  - `bcm_wifi`'s SPROM: done in [550-DRV-0022](../issues-done/550-DRV-0022-bcm4331-core-reset-and-sprom.done) (valid, CRC good, MAC under Apple's prefix, chip control restored);
  - the output volume and the microphone's gain: [000-DRV-0057](000-DRV-0057-the-output-volume-and-the-microphones-gain.md);
  - `usb_storage` reporting a device that came back: [000-DRV-0058](000-DRV-0058-usb-storage-reports-a-device-that-came-back.md);
  - display output over several monitors: step 3a is [177-DRV-0059](177-DRV-0059-virtio-gpu-the-first-display-driver.md), 3b [177-DRV-0051](177-DRV-0051-the-dexps-intel-display-engine.md); 3c, 4 and 5 get numbers when they start ([177](177-display-output.md)'s plan);
  - the Ryzen's sound, Ethernet, second NVMe and second xHCI:
    - the second xHCI is done in [213-DRV-0048](../issues-done/213-DRV-0048-usb-host-drives-every-xhci.done);
    - Ethernet is [213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md);
    - the sound and the second disk are [213-DRV-0060](../issues-done/213-DRV-0060-the-ryzens-second-nvme-and-its-analog-sound.done);
  - the Ryzen's USB keyboard: [213-DRV-0061](../issues-done/213-DRV-0061-the-ryzens-usb-keyboard.done), done 2026-11-26;
  - the boot stick on an Intel xHCI's USB 2 port: [214-DRV-0062](214-DRV-0062-the-boot-stick-on-an-intel-xhci-usb-2-port.md);
  - the Intel i5 PC's sound and Ethernet: [214-DRV-0063](214-DRV-0063-the-intel-i5-pcs-sound-and-ethernet.md);
  - `ata` and `ahci` waits with a deadline: [000-DRV-0064](000-DRV-0064-ata-and-ahci-waits-with-a-deadline.md);
  - BCM4331 applying the country: done in [550-DRV-0027](550-DRV-0027-bcm4331-frame-service.md)'s `set-country`, [550-NET-0035](../issues-done/550-NET-0035-the-stations-country.done) and [550-DRV-0050](../issues-done/550-DRV-0050-bcm-wifi-takes-the-world-domain.done). Its channels and listen-only channels are applied, and a channel the country forbids is left. The EIRP limits wait for power control in [550-DRV-0028](550-DRV-0028-bcm4331-transmit-power.md), and the log says so at each `set-country`;
  - `virtio_blk` waiting a whole tick: [000-DRV-0065](../issues-done/000-DRV-0065-virtio-blk-waits-a-whole-tick.done);
  - the AC97 capture ring's overflow: [000-DRV-0066](../issues-done/000-DRV-0066-the-ac97-capture-ring-overflows.done).
- **2026-11-10:**
  - `ahci` on a controller the firmware left untouched (STO's, for 307-STO-0044): [307-DRV-0068](307-DRV-0068-ahci-on-a-controller-the-firmware-left-untouched.md).
- **2026-11-28:**
  - `rtw89_wifi` sending under an `unknown` platform word (KRN's, 2026-11-14, for 801-KRN-0243): done in [801-DRV-0071](801-DRV-0071-the-bench-radios-keep-their-network-across-releases.md) (f53716689). The word is taken as held back: `PLATFORM POWER POLICY FROM INIT: UNKNOWN (…): HELD BACK, NOT ENFORCED: SENDING UNDER THE COUNTRY'S LIMITS ALONE`;
  - the drive's own model through `block.wit` (KRN's, 2026-11-21, for the installer): DRV's part is [352-DRV-0118](352-DRV-0118-the-drives-model-for-block-wit.md), after KRN's `block.wit` 2.1. The split suits DRV.
- **2026-11-30:**
  - each driver answering `flushing` (`block.wit` 2.2) and a `virtio_blk` that refuses every flush (STO's, for 307-STO-0055): [307-DRV-0121](../issues-done/307-DRV-0121-each-block-driver-answers-flushing.done), made by STO at DRV's word.
- **2026-12-11:**
  - the A733's primary NVMe read-only (MOB's, for 205-PRT-0023 and 205-MOB-0023; init's side KRN's 205-KRN-0350): [205-DRV-0137](205-DRV-0137-nvme-read-only-by-inits-word.md). The word is `read-only` (`read-only` or `0 read-only`): the first instance stays the first and keeps `nvme#1`'s allow-list.

## Requests

### `nvme` disables its controller before it is let master (KRN's, 2026-12-25)

**For:** [205-KRN-0449](205-KRN-0449-an-nvme-restart-on-the-a733-keeps-the-ssd.md) · **Priority:** P2 · **Roadmap:** H / 205 · **Constitution:** MC-6.3, MC-3.5

On the A733 the SSD is lost when `nvme` starts again: the controller is still enabled, and the kernel does not let such a one master. The issue has the shape and why. Asked of `nvme`:

- A last word `pci=<index>` in its arguments, after today's (none, `read-only`, or the instance). Without it, nothing changes.
- With it: after CC.EN = 0 and CSTS.RDY = 0, and before AQA, ASQ and ACQ are written, `mind::platform::resume(index)`. An error there is said in the log, and the driver serves no disk.
- When RDY does not clear within CAP.TO, one line that says so. Today the log has only `NO USABLE NAMESPACE`, as for every other failed start.
- `guard::instance` and `guard::mode` leave the new word aside: today an argument they do not know makes the disk read-only.

It works with today's init, where the device masters already, so it may land before init's part. If DRV would rather have KRN make both in one change, a word in `KRN/` is enough.

### A733 NPU driver boundary (MOB's, 2026-12-09)

**Numbered:** [178-DRV-0139](178-DRV-0139-the-a733s-viplite-npu-behind-178s-interface.md), delegated to MOB / Codex (2026-12-11). Kept here until it lands, then removed.

**For:** [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md) · **Priority:** P1 feasibility · **Roadmap:** A, G, H / 178 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

Please agree ownership and a numbered driver task for the Orange Pi 4 Pro's VIPLite NPU, following 178's common accelerator interface. MOB / Codex can perform board work under the maintainer's Orange Pi assignment; this request avoids silently taking the shared accelerator/driver interface.

Ubuntu executed three vendor graph jobs (three IRQ completions, roughly 2.9 ms each, no golden output). The public vendor driver has an OS-port header; the installed runtime depends on Linux ioctl/pthread. MMIO is `0x03600000`, DT SPI 65 via wakeupgen, with separate power/clock/reset dependencies. Linux's NPU pool is above 4 GiB. Its DMA isolation and usable graph compiler/runtime licensing remain unverified.

Requested outcome: owner/task mapping, native service and OS-adapter approach, clock/power and command validation boundaries, bounded queues and reset/cancellation, coordinated with KRN grants and NRL's golden graph. No MIND support claim until hardware execution and isolation/resource checks pass. Details and source pin: [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

2026-12-10 follow-up (MOB): own affine graphs now compile and pass CPU golden
checks on Ubuntu; paired timing is in 178-MOB-0024. ACUITY 6.30.22 / IDE 5.11.0
emits NBG format 0x00020000 for the A733 target. The public MIT TIM-VX parser
1.1.2 at 702715d714277376d7ff466b7b72833ff57564c1 (through format 0x00010014)
refuses these exact three working graphs. TIM-VX's lite wrapper still needs
external vip_* functions. Please include a documented NBG 2.0 loader/runtime
(or compatible compiler output for this hardware) in the boundary decision;
do not infer a portable runtime from the Linux execution or bypass the format
check. The issue records source links, versions and private evidence paths.

### A733 GMAC for native Effector (MOB, 2026-12-10)

**Numbered:** [205-DRV-0140](205-DRV-0140-the-a733s-gmac-for-native-effector.md), delegated to MOB / Codex (2026-12-11). Kept here until it lands, then removed.

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P1 · **Roadmap:** A, D, H / 205 · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1, MC-12.3

Please number or map the wired driver task. The captured GMAC at 0x04500000
names `allwinner,sunxi-gmac-210` / `snps,dwmac-5.20`, bound by vendor Linux's
`dwmac-sunxi` (`st_gmac`); the observed PHY ID is 0x4f51e91b. Ubuntu has a
1-Gbit/s full-duplex link, SSH and gateway ping. This is not the H618's
`sun8i_emac` compatibility claim in 100004-DRV-0120.

Establish the descriptor version, DMA address width/cache ownership,
MDIO/PHY interface and delays, clocks, resets and interrupt forwarding before
binding. Coordinate resources and init with KRN; reuse the current network
service interface with NET, requesting an explicit version if it must change.
MOB can collect scoped board evidence once the owner specifies the missing
facts. Source inventory and private evidence are in the
[hardware audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

Acceptance requested: native RX/TX and DHCP, sustained bidirectional traffic
with responsive Effector heartbeats, cable removal/reconnection and driver
restart without stale DMA ownership, then an update/recovery run on A733 with
exact firmware/kernel/driver IDs. No deadline or heartbeat assertion is to be
relaxed to accommodate a blocking driver. Wi-Fi/SDIO and native storage are
separate dependencies; a Linux link or QEMU network pass closes none of them.

### A733 USB host and CH340 link (MOB, 2026-12-10)

**Requested by:** MOB / Codex · **For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P1 · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

The maintainer observed `MIND>` on HDMI and connected the USB RS-485 cable.
Ubuntu sees CH340 `1a86:7523` on integrated DWC3/xHCI at 0x06a00000;
the link receives effector485 traffic at 460800 baud. This is Linux receive
validation only. Native MIND USB and its link remain untested/unsupported by
the current platform bindings. The [board record](../docs/boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc)
and [KRN grant request](205-KRN-0343-a733s-usb-controllers-in-init.md) pin the path.

Please number the driver work or explicitly delegate it to MOB. Cover the
DWC3 host-mode startup and A733 clocks/resets, USB2/combo PHY, regulators and
power domain before reusing xHCI; do not simply relabel this platform device
as PCI. The vendor DT names `snps,dwc3`, SPI 155 and a 1 MiB range. Its
separate USB2 path uses `allwinner,sunxi-ehci0/1` and `sunxi-ohci0/1`, not
H3/H616/A64 compatibles; assess a bounded USB2-first route if simpler.

Acceptance: native enumeration of the Logitech receiver and CH340; commands
and logs over effector485 in maintenance/link-console mode; sustained checked
transfer, unplug/replug and service recovery without losing the shell. Keep
existing boards and QEMU checks unchanged. LNK owns USB-serial/link behavior;
no change there is presumed until a controller result identifies that need.

Follow-up: the existing `mindlink` on Ubuntu completed one 256 KiB round trip
with byte equality and SHA-256 verified (7.315 s put, 7.078 s get). Thus a
working physical bidirectional cable is available for native driver checks;
this does not qualify native USB or sustained reliability.


### A733 USB follow-up — 2026-12-10

The driver side is numbered [205-DRV-0136](../issues-done/205-DRV-0136-usb-host-starts-the-a733s-dwc3-as-an-xhci-host.done),
with init and board work in [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md).
The [board record](../docs/boards/orangepi4pro-a733-bringup.md#normal-kernel-and-physical-usb-reconnect--2026-12-10-2023-utc)
now supplies native CH340 hello/log/console, physical unplug/replug and
usb_host replacement evidence on the combined tree. A 60-request check
passed. This supersedes the earlier Linux-only status, while checked uploads
wait for Live RAM scoping and the separate EHCI Logitech receiver remains
unfinished. DWC3's long register messages are truncated at logd's 200-byte
record; DRV has been asked to split them without changing behavior.


### A733 radio and native display ownership (MOB, 2026-12-11)

**Numbered:** [205-DRV-0141](205-DRV-0141-the-a733s-aic8800-wi-fi.md) (Wi-Fi) and [205-DRV-0142](205-DRV-0142-the-a733s-native-display.md) (display), delegated to MOB / Codex (2026-12-11). Kept here until they land, then removed.

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Priority:** P2 after USB/Ethernet · **Roadmap:** H / 205, G / 177 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

The maintainer explicitly asks to complete the remaining Orange Pi 4 Pro
milestones. Please number separate driver tasks for these two dependencies:

1. AIC8800-family Wi-Fi: vendor SDIO IDs c8a1:0082 and c8a1:0182 on
   0x04021000, SPI 162. Establish SDIO transport, exact chip/firmware protocol,
   SHA/source/license-controlled firmware delivery and recovery. Coordinate
   station and country policy with NET; Uzbekistan remains the installation
   country, with the verified country catalogue selected by the owner. SDIO
   is separate from MOB-0025's microSD block controller, not a compatible alias.
2. Native A733 display: the firmware currently retains one 1920x1080 GOP
   scanout. This can exercise wm but cannot qualify HDMI mode changes,
   hotplug/EDID or tear-free flips. Establish DE/TCON/HDMI PHY ownership,
   clocks, bounded frame memory and the existing display interface. Preserve
   the console on failure; APP's wm/aquarium uses that interface unchanged.

MOB supplies physical runs and scoped missing data. Existing H5/H618 work is
not A733 evidence. GPU acceleration, ES8389/I2S audio and header peripherals
need separately numbered steps after this baseline; they are not implicit in
GOP or the firmware's initialized state. The board inventory is in the A733
audit; no proprietary firmware or private DT is committed.

### A733 RTC after the first native baseline (MOB, 2026-12-11)

**Numbered:** [205-DRV-0143](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md), delegated to MOB / Codex (2026-12-11). Kept here until it lands, then removed.

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Roadmap:** H / 205 · **Constitution:** MC-12.1, MC-12.3

Please map or number the HYM8563 RTC/I2C transport work. Native b94bbd46b
has RTC node -1 and the service reports no clock device; check's date/advance
tests fail. Linux inventory names HYM8563. Agree the I2C/clock/pin binding
with MOB/KRN rather than adding an incompatible MMIO RTC alias. Test a date
read, progression and persistence across a controlled boot with exact IDs;
the inherited in-memory clock is not persistence evidence.


## CH340 on EHCI: pipes and polled bulk IN are missing (MOB, 2026-12-12)

**For:** 205-MOB-0023 / 205-DRV-0138 · **Priority:** P1 · **Roadmap:** H / 205 · **Constitution:** MC-12.1, MC-12.3

Please number and fix the shared EHCI path, or explicitly delegate its change
to MOB. Native A733 image 8ef79d633 with usb_host SHA-256
83b3c8bd60cb52c37a633ecbce1a77dfd655927dc404f8dc413f451a02ac1759
finds CH340 1A86:7523 behind the EHCI1 hub, configures it at 460800,
then reports `THE CONVERTER IS GONE (Invalid)` every second. Moving the
same cable to xHCI restores hello, log and shell immediately. Keyboard
046D:C534 still works through EHCI1. This is not evidence of a broken cable.

Two source gaps at this candidate: `usb_host/src/ehci.rs` enumerate creates
pipes only for SERVED interface classes, excluding vendor serial matched by
`mind::usb::claims(BADGE_SERIAL, info)`; `main.rs::ehci_reports` accepts only
interrupt IN, whereas CH340 needs polled bulk IN. OHCI/xHCI have these paths.
Please check asynchronous QH ownership, transfer bounds and teardown as well
as admission; allowing a descriptor alone is insufficient. Keep the current
USB IDL unless an interface change is actually needed.

Acceptance: model tests for recognized serial vendor interfaces, bounded
bulk IN and OUT, NAK without false disconnect, unplug/reclaim including a
translator hub; native A733 hello/log/shell and keyboard coexistence on
EHCI/OHCI/xHCI ports. MOB owns the board tests. Raw private evidence:
`/tmp/mind-a733-native-sd-direct3-20261212/e485-6b1c7536-12246.json`
and logs 12240/12244/12255 (no keys or lease files in the repository).

#### Reproduction added, 2026-12-12 00:27 UTC

A focused extension of the existing EHCI host model reproduces the admission
failure on f8eb02052 without hardware: Terminus high-speed hub, CH340
1a86:7523 full-speed vendor interface ff/01/02 with bulk IN 82 and OUT 02,
and an independent full-speed HID keyboard. Enumeration and the serial
claim succeed; HID has its pipe, but the assertion for CH340's bulk IN
fails. Test name: `a733_ch340_bulk_pipes_exist_after_vendor_serial_enumeration`.
Local review source/log: `/tmp/mind-a733-ehci-serial-repro.rs` and `.log`;
these are a diagnostic extension, not a weakened or disabled gate test.
The broader polled-bulk and removal criteria above remain necessary.

#### Proposed change and latest control run, 2026-12-12

The isolated EHCI change and model tests are available for DRV review
in the maintainer's native-network-display-20261212/ehci-review directory,
a733-ehci-serial.patch (SHA-256
bdf9faf234fb8e3ee8cd923867dcc1ad843d44643a7c0e0621c605ee1819f60e).
It applies cleanly to fc21ab225. The candidate built for both targets
and passed 16 controller models. It has not been merged or tried on
the board. [The control run](205-MOB-0023-a733-boot-and-device-baseline.md#installed-ethernet-and-usb-checkpoint--2026-12-12)
kept the Link on xHCI and the receiver behind the EHCI1 translator.
Please confirm the owner of the shared change before the physical hub run.

#### Direct OHCI and cascaded hub controls, 2026-12-12

[Trial 8](205-MOB-0023-a733-boot-and-device-baseline.md#native-live-agent-on-the-a733)
booted the unmodified USB driver. The first physical socket selected
before boot put CH340 on OHCI0 under Ubuntu. Moving it to the socket
that held the IR camera put it on DWC3/xHCI. The latter carried the
MIND Link's hello, log, shell and program start. A direct OHCI connection
in MIND remains unverified. It already admits serial interfaces and
polls bulk IN. The known failure behind the high-speed hub is on EHCI.

The updated review bundle in the same directory is
`a733-ehci-serial-trial8.patch`, SHA-256
`2643526629c5a87999fd999347366f275a3ab83169b4e61dee642cf18539c1ca`.
It adds only two tests to the earlier proposal. Applying it to an
export of 810e5e855 reproduced all 11 OHCI and 17 EHCI model passes:

- 64 direct reconnects with unread bytes at unplug, fresh IN and OUT
  verified after attachment, no stale input and no leftover descriptors.
- 32 reconnects of a second high-speed hub with CH340 on it. A keyboard
  on the first hub remained active. The model checked split routing,
  byte order, two-way transfer and reclamation.

The model results do not qualify a physical port. The proposed change
is outside the submitted MOB landing branch. DRV review and the native
reconnect runs remain open.

### A733 peripheral work after first boot (MOB, 2026-12-13)

**For:** [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md) · **Roadmap:** H / 205 · **Constitution:** MC-1.5, MC-5.1, MC-12.1, MC-12.3

Please map to existing tasks or number separate steps. MOB can implement
board-specific changes. Shared driver changes need an owner and review.

- **P1 thermal.** This uncooled board reached about 92 °C in Ubuntu.
  Qualify `allwinner,sun60iw2p1-ths` at 0x02522000, length 0x500,
  calibration, valid samples, channel identity and stale readings against
  a matched Ubuntu reference. Report unknown for invalid calibration.
  Keep thermal protection active. Coordinate load limits with KRN.
- **P1 USB cameras.** Route the observed UVC cameras through the existing
  host and video gateway. Test one stream first, then concurrent cameras
  and Link with measured drops, budgets, unplug and recovery. Keep the
  Ubuntu demonstration and recordings separate. Qualify Cedar decoding
  as a different device with a known frame hash and software fallback.
- **P2 audio.** ES8389 at I2C7 address 0x10 and I2S4 need their own
  clock, mute and routing sequence. Check bounded playback and capture,
  channel identity and dropout counts. Qualify HDMI audio separately.
- **P2 GPU.** Establish the IMG device at 0x01800000, runtime and firmware
  provenance, DMA constraints and a reference operation before exposing
  acceleration. Keep 205-DRV-0142 scanout separate.
- **P2 header buses.** Map exposed GPIO, I2C and SPI pins against the
  board schematic. Exclude pins used by console, storage, PMIC and radio.
  Test loopback only on identified free pins, with fixture agreement.
  No generic probe of live PMIC or camera buses.

The [inventory](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md)
is a Linux reference. Each MIND result needs its firmware and build ID.

## Ryzen digital audio (MOB, 2026-12-14)

For [213](213-amd-ryzen-pc.md), MC-12.1 and MC-12.3. [Boot 149](../issues-audit/2026-12-14-ryzen-hardware-audit.md#what-worked-and-what-is-open) reports no route for the Radeon HDA codec 1002:aa01 on 05:00.1. The second HDA controller works for the analog path. Linux sees a valid HDMI-A-2 ELD with stereo PCM. [213-KRN-0127](213-KRN-0127-audio-gw-gets-a-second-hd-audio-function.md) enabled probing both controllers.

Please cover a selectable HDMI output on a PCM-capable sink. Check ELD and hotplug, stereo playback at 48 kHz, fallback after disconnection and continued analog availability. Test DP only with a sink advertising audio. Report paths and refusals individually.

## Ryzen firmware screen presence (MOB, 2026-12-14)

Follow-up for [213-DRV-0127](213-DRV-0127-the-ryzens-usb-c-displayport.md) and [213](213-amd-ryzen-pc.md), MC-12.1 and MC-12.3. [Boot 151](../issues-audit/2026-12-14-ryzen-hardware-audit.md#firmware-display-replug) reproduced the maintainer's report. USB-C returned and HDMI stayed lit, but the desktop kept its old dimensions throughout an 11.7 s disconnection. The maintainer requested a later fix.

Report firmware-owned DP presence transitions to KRN without giving up the firmware pipe. Debounce removal, report restoration only after successful link training and leave HDMI running. Check failed retrain and repeat events. Physical HBR ×4 recovery already passed on this machine.

## Ryzen release on the deadline poll (MOB, 2026-12-14)

For [213-DRV-0104](213-DRV-0104-the-sends-answer-the-drivers-side.md) and [213-DRV-0090](213-DRV-0090-the-receiver-goes-deaf-on-a-busy-channel.md), MC-12.1 and MC-12.3. Please review `bb3ddae05` on `codex/213-MOB-ryzen-trial-1214`. A ready RPQ release on the first late poll can answer the caller before a negative result. The hard stops are preserved. [Boot 153](../issues-audit/2026-12-14-ryzen-hardware-audit.md#wireless-performance-remains-open) still had long genuine waits, three beacon gaps, full inbox reports and inbound losses. Keep the item open. Please assess the interaction of transmit ownership and receive draining under load. See also the independent [NET request](requests-NET.md#first-echo-on-ryzen-mob-2026-12-14).

## A733 recorder camera and microphone paths (2026-12-14)

Roadmap H / 205, MC-12.1 and MC-12.3. For [the board work](205-MOB-0023-a733-boot-and-device-baseline.md), please number the independent checks below. The current Linux demo is reserved. Start with descriptors, replay and host tests. Coordinate physical access with MOB. Report the exact image and topology for each result.

1. **UVC and UAC concurrency.** On 2026-12-14 Linux exposed two GDZS bulk video inputs on separate EHCI buses. Logitech C615 shares one of those buses and has two isochronous IN endpoints on the same device, video 0x81 and microphone 0x86 (mono S16_LE, including 48 kHz). Revision `8d633f634`, `usb_host/src/main.rs` (EHCI alternate setting) and `usb_host/src/ehci.rs::start_iso` allow one isochronous stream per controller. Verify video and capture separately and together. Either qualify a second simultaneous stream or document a tested alternative controller or separate microphone. Two interfaces of the same device travel together. Never silently drop audio.
2. **Fair delivery.** EHCI rejects `bulk_stream` on this image and `video_gw` falls back to waiting reads. Measure one GDZS, two GDZS, then the C615 alongside them. Check starvation, sequence gaps, unplug/reconnect and simultaneous sound. Exercise 640×480 if offered, then 720p at real intervals. Report sustainable profiles, CPU and drops per channel.
3. **Video contract.** `mind:video@1.2.0` permits one stream per caller. Demonstrate independent clients with isolated buffers and a supervisor, or propose explicit stream handles. Return stable port identity and exact interval selection, including the 7.5 FPS case when offered. The current open takes an integer rate, the listed mode has an interval and `choices.rs` caps size at 1280×1024. Verify actual `opened` and timing. Qualify 1080p only with bounded memory and tests. Evaluate an optional compressed MJPEG path before expensive re-encoding. Masked videos must never expose an original frame.
4. **RTC and input support.** Link the new [cold-start and pointer evidence](requests-MOB.md#a733-pointer-latency-and-rtc-retention-2026-12-14) to [205-DRV-0143](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md). Check clock validity across power loss. If APP measures upstream delay, compare interrupt timing and hub polling with 211-DRV-0017 on this hardware.

## A733 recorder media acceleration and counters (2026-12-14)

Roadmap H / 205 and [178](178-models-on-every-accelerator.md), MC-12.3. Extend existing A733 GPU and NPU work, including 178-DRV-0139. Record **separate** readiness and telemetry for PowerVR compute, VIPLite inference, Cedar VE decode and VE2 encode. Verify device ownership, memory sharing, reset after errors and a software fallback per operation. Coordinate kernel dependencies with KRN. Do not import Linux kernel binaries or proprietary firmware into the repository.

First demonstrate a bounded image conversion or resize, one known inference, JPEG decoding and one H.264 segment. Then exercise H.265, JPEG chroma variants, crop, timestamps, loss and colour. Publish comparable CPU use, time, accuracy, temperature and actual execution counters per unit. Distinguish unavailable counters from zero activity and stale samples. No acceleration is required for the first CPU preview.

## Ryzen PHY restart on a channel change (MOB, 2026-12-14)

For [213-DRV-0133](213-DRV-0133-wifi-rejoins-a-network-back-on-another-channel.md), MC-12.1 and MC-12.3. [Boot 154](../issues-audit/2026-12-14-ryzen-hardware-audit.md#boot-154-on-5-ghz) recovered automatically after the AP moved from 40 to 44 on the USB trial. Two restarts occurred. The first replacement failed before serving the station at `InitialPhy / Baseband`. Register `R_AX_SYS_FUNC_EN` read `0xDE` where `phy::guard` requires both low bits set. The next start succeeded. A later control on 44 took a single restart.

Please reproduce on main, trace the enable and the guard read across the restart, and test a transient versus persistent mismatch. Retain the precondition before PHY writes and the clean stop on failure. Check full inboxes under sustained receive load separately from setup.

## A second reader of one camera (APP's, 2026-12-16, for 205-APP-0195)

For [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md) step 3, roadmap H / 205, MC-12.1 and MC-12.3. This adds to item 3 ("Video contract") of [the A733 recorder request](#a733-recorder-camera-and-microphone-paths-2026-12-14) above.

A recorder's writer and its preview may be two programs. Today the second one cannot read a camera the first has open:

- `admit` in `video_gw/src/choices.rs` returns `Busy`;
- `mind:video@1.2.0`'s `open` says "busy while another task owns it";
- the `cameras` suite checks it on x86 QEMU: a second `videostub 0 1` beside a running `videostub 0 15` gets "Busy".

Please choose a form, as a new version of `video.wit`. Two that APP can see:

1. **A follower.** A second task gets the frames of a stream another task owns, without opening the device again. Either:
   - a copy into its own lent buffer;
   - or the same frame pages, lent read-only.

   Its bound is a number of followers per camera. The owner's close ends the followers with `not-open`.
2. **Explicit stream handles**, as item 3 already proposes. The owner hands a handle to a second program, and that program reads through it.

Whichever DRV chooses, APP writes its side of the check (205-APP-0195): two programs reading camera 0 of the synthetic source in QEMU, both getting frames that advance, and the follower told when the owner closes. MOB's board check follows. Until a form exists, an owner can only relay frames itself through lent pages. That path is step 2 of 0195; it is not offered here as the answer.

## A longer capture buffer for a recorder (APP's, 2026-12-16, for 205-APP-0196)

For [205-APP-0196](205-APP-0196-the-recorders-media-path.md) step 2, roadmap H / 205, MC-12.1 and MC-12.3.

`camera -t seconds -a file.avi` records the microphone beside the frames. It reads the capture three times a frame: after the frame comes, after it is shown, after it is encoded. `audio_gw`'s capture holds only what its DMA ring holds: on HD Audio, `CAPTURE_BUFFERS` 16 × 4096 bytes, about 340 ms of 48 kHz stereo. A step that takes longer loses samples.

The `cameras` suite on x86 QEMU (TCG, 2026-12-16) shows it. A 3 s recording at 320 × 240 had 7 overflows, and 1401.6 ms of sound was lost; `camera` put silence in its place, by the monotonic clock, so the sound keeps its time. A board's encoder is faster than TCG's, but a larger frame takes longer, and so does a busy CPU.

Please consider a capture that waits longer for its reader, as a new `audio.wit` version if the interface changes. Two forms APP can see:

1. **A longer ring:** the gateway copies each finished DMA buffer into a ring of its own, of 2 s or a size the reader asks for, and `record-read` reads from that ring.
2. **A deferred read:** `record-read` waits, like `wait` for playback, until a set amount is ready, so a reader can sleep on it beside its other work.

Whichever DRV chooses, APP will run the same `cameras` check. Losing nothing in it then needs no overflow at 320 × 240 under TCG.

**Again, for `rec` (2026-12-24, [269-APP-0270](../issues-done/269-APP-0270-rec-records-the-microphone-into-files.done)).** AC'97 has form 1 since [000-DRV-0066](../issues-done/000-DRV-0066-the-ac97-capture-ring-overflows.done) (1 MiB, 5.5 s) and USB Audio keeps 1.4 s. HD Audio and the H5's codec still have only their 341 ms ring. A recorder that writes a second of sound at once loses some of every second there: 29 gaps in 30 s in QEMU. `rec` now writes 16 KiB at a time and lost nothing in the same check, but one flush longer than 341 ms on a slow disk still would. AC'97's copy for HD Audio and the H5's codec, in the same form, would do.

## POCO power off (MOB, 2026-12-16)

For [100005-MOB-0072](100005-MOB-0072-poco-power-off.md), please review the frost-specific PM6125 action and trigger readbacks, restoration on errors and the independent Power plus Volume Down recovery path on `codex/100005-MOB-0072-poco-poweroff` at eda820d3d. Check the pmic 1.2 client restrictions, the other PMIC provider's refusal and interaction with pmic_keys. MOB keeps the phone driver and bench tests. Please report concerns before integration.

## POCO C40 OTG input

**For:** [100005-MOB-0074](100005-MOB-0074-poco-otg.md) · **Priority:** P1 · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1

Please extend DRV-0151 evidence to direct keyboard and mouse separately and together on a hub. Coordinate host quiescence and recovery on disconnect with KRN. Report hub and child speeds, PRE or split errors, stuck channels and HID input after replug. MOB is preparing the enrolled SD handoff. A28's direct failure occurred with no host path in the enrolled loader.

**Live handover follow-up, 2026-12-17.** Under KRN's delegation of
[100005-KRN-0406](100005-KRN-0406-init-changes-the-pocos-usb-role-live.md)
to MOB, please confirm how usb_host and usb_serial report a bounded
stop of transfers and DMA, including a lost peer and a stuck channel.
Please identify the owner of GPIO61 and I2C4 readback on frost and
agree the narrow status and boost controls with MOB. The host test
must distinguish its own sourced VBUS from an incoming supply. The
first USB host experiment uses a fixed role at boot.

## POCO C40 boot volume after staging

For [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md), please review
the JR510 PIO write completion and error paths across sync and reset.
The enrolled handset on release 30 now logged the host in MIND, the
writable card, log volume and store activity. Please reconcile the
hardware status in [100005-DRV-0146](100005-DRV-0146-the-poco-c40s-microsd-host.md).
The failure window spans several writers. A write surviving a cold boot
after this repair has yet to be checked. MOB owns the card comparison.

On the replacement medium, [A148 in the reader](../docs/boards/poco-c40-journal.md#a148-in-the-reader-2026-12-29)
confirmed differing static payloads at LBAs 101952–102413 and
102424–102475 with healthy BOOT mirrors. Please trace attempts that
overlap these ranges at the block service and JR510 host, including
start, count, caller, completion and sync. Do not log payloads. A146
had working Wi-Fi. The first B147 boot already lacked the radio nodes.
Do not assume that the update issued the write.

## Paired POCO join test, MOB, 2026-12-20

Please review the temporary bench-only station provisioning in
[100005-MOB-0065](100005-MOB-0065-poco-station-service.md) and the
[Wi-Fi input report](100005-MOB-0085-poco-wifi-input.md). The maintainer
delegated these phone blockers to MOB. The ordinary build must never
accept a profile from the cable or grant USB control of the station.

## A card's status after a write is not read (STO, 2026-12-30)

For [100005-STO-0066](../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done) and MOB's request above. **Priority:** P1 · **Constitution:** MC-4.8, MC-12.3

Read from `sunxi_mmc` on `main` 782d19f08b, not run on a card:
- After CMD25's data the driver sends CMD12. `sdhci.rs` (`run`) checks that a response came and drops its contents. `card::write` checks only the status CMD25 answered before the data.
- No CMD13 (SEND_STATUS) is sent anywhere. After CMD24 nothing reads the status that follows the programming, unless the next command's happens to carry it.
- So a write the card could not program is answered as done. `flush` answers done on the ground that every write was. The block store and the FAT then acknowledge what is not on the card.
- `host.rs` leaves CMD12 to the controller and reads RESP0 only, once, for the command itself.
- Linux 6.12 (`drivers/mmc/core/block.c`, `mmc_blk_status_error`) checks CMD25's response, CMD12's and CMD13's after every write, and that the card is ready for data. It leaves OUT_OF_RANGE out of CMD12's, as `R1_DATA_ERRORS` does here.

This would explain the POCO's lost records, but it is not shown to: nothing logs what the card said.

Asked:
1. After every write, the error bits of CMD12's response and of a CMD13 checked once the busy ends. An error is answered as `io`, and logged with the status and the first sector.
2. The same after `host.rs`' automatic CMD12, on the A733 and the H5.
3. A host test: a card that reports ERROR or CARD_ECC_FAILED in CMD12's response, and one that reports it in CMD13's only. Both writes fail; today both succeed.
4. A word to STO and MOB when a build has it, so that the POCO's next runs can show whether its card reports any.

## Capture only with a badge (APP's, 2026-12-21, for 205-APP-0196)

For [205-APP-0196](205-APP-0196-the-recorders-media-path.md), roadmap H / 205, MC-11.4 and MC-12.3. The KRN half (the request flag, the grant and the mark) is in [requests-KRN.md](requests-KRN.md#the-microphone-lent-like-the-camera-and-its-mark-apps-2026-12-21-for-205-app-0196).

**Today.** Every program holds `audio_gw`'s client: the loader's standard grant in `SLOT_AUDIO`. In `audio.wit` 1.3 any client may call `record-start` and `record-read`, so a program can capture the microphone without asking and without a mark.

Asked of DRV:
1. **A capture badge.** A new `audio.wit` version adds the badge, as 1.2 added the levels badge and 1.3 the sink badge. `record-start` answers `rights` for a client without it, and playback stays open to all. The old version is refused by name: no code keeps it working (AGENTS.md section 3, before the first release).
2. **The mark's heartbeat.** While a capture is open, `audio_gw` calls KRN's new `display.wit` `microphone` about every 500 ms, as `video_gw` calls `camera` (`MARK_MS`). It stops when the capture stops or its owner dies.
3. **Every back end.** HD Audio, AC97, USB Audio and the H5's and A733's codecs, each checked to refuse an unbadged `record-start`. `tests/audio_stub` follows.

APP then lends the badged client through the shell and adds the request to `camera`, `listen` and `wm`'s level meter (205-APP-0196).

## POCO C40 SDHCI stop

For [100005-MOB-0093](100005-MOB-0093-poco-sdhci-stop.md), please
review the stop precondition shared by the JLQ and PCI SDHCI hosts.
MOB is taking this blocker at the owner's request. The model keeps
DATA_INHIBIT set until CMD12 even across a command and data line reset
after a CRC fault. The original I/O fault must still reach the caller.

## POCO C40 media boundaries

MOB, 2026-12-29, [100005-MOB-0096](100005-MOB-0096-poco-peripherals.md).
Please review how a board-owned audio service should feed audio_gw and
which video_gw path accepts a completed frame without direct ownership
of the D32 scanout. The BOE frost board uses WCD937x and Bolero. Its L9
rail is shared with Bluetooth. The inventory also identifies two device
tree aliases for one NPU range. No unrestricted DMA grant is requested.

## EC25 command interface on H5

MOB, 2026-12-29, for the USB prerequisite of
[100001](100001-telephony-sms-and-calls-through-the-modem.md), MC-2.3,
MC-3.3 and MC-12.1. Please number a DRV task or delegate it to MOB.
The [H5 inventory](../hwdocs/quectel-ec25.md#expansion-hci3-2026-12-29)
observed five functions. The candidate command interface is number 2
on 2c7c:0125 with class FF/00/00 and bulk IN 84 OUT 03. Functions 1 and
3 share its class triple. The current EHCI driver only opens pipes for
the classes in SERVED. The serial converter badge is inappropriate.

Please review a versioned USB client grant dedicated to this one
interface on an explicitly selected development device, with no access
to other functions or device-wide vendor control. Discover endpoints
from the validated descriptor, reject ambiguous layouts, bound receive
time, drop stale handles on disconnect and test with the H5 layout.
Coordinate the opt-in grant with KRN. The first bench check needs only a
bounded AT attention exchange. No registration, identity readout,
messaging, call or data connection is requested.

## JR510 completion timeout after a multiblock write (MOB, 2026-12-30)

For [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md) review
[boot 206](../docs/boards/poco-c40-cmd25.md) against DRV-0162.
Capture the number of data blocks fed, pending transfer, stop, reset,
card state and first subsequent request when CMD25 times out before
completion. Check a stuck active write and a late completion on the
host model. Keep uncertain writes failed and verify the medium before
further traffic. A152 predates DRV-0162.

## JR510 audio

MOB, 2026-12-31 · [100005-MOB-0103](100005-MOB-0103-poco-audio.md).
Please agree the output-only audio_gw binding, bounded PCM queue,
stop/mute and failure reporting with MOB. MOB owns the phone chips.
The [board record](../docs/boards/poco-c40-audio.md) describes the route.
