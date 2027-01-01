# 213 — An AMD Ryzen PC: the maintainer's Ryzen 9 5900HX machine

**Type:** main task, porting · **Owner:** `PRT` (kernel session), with `KRN` and `DRV` · **Priority:** P1 · **Status:** parked — platform retired (2026-12-20, the maintainer: the Ryzen machine is no longer available) · **Blocked by:** — · **Roadmap:** track H · **Constitution:** MC-12.1, MC-12.3

> **Platform retired (2026-12-20).** At the maintainer's word («ryzen исключить надо из прогонов, той платформы у нас больше нет»), this Ryzen 9 5900HX machine is no longer available and is excluded from all future hardware and Effector runs. Evidence recorded on it through 2026-12-14 stands for those tested builds and configurations only (`MC-12.1`); open tasks that waited solely for a Ryzen hardware run move their remaining generic checks to QEMU/host models or other available x86 machines under [174](174-full-use-of-pc-hardware.md).

## Problem

The first run on an AMD machine (2026-10-13, `fast-test` 28d9c3d, three boots, `log:boot0001.log`–`boot0003.log`, `log:hw0001.txt`–`hw0003.txt`): an AMD Ryzen 9 5900HX (Zen 3, 8 cores, 16 threads, family 0x19 model 0x50), 32 GB, a Radeon Vega iGPU (1002:1638) driving a 2560 × 1440 screen through the firmware's GOP (BGR, stride 2560, at 0xD0000000 in the GPU's BAR0), AMI firmware with an AMD IOMMU (IVRS) and no battery: a desktop or mini PC.

**What worked:**
- the bootloader, the signed manifest and the kernel: 16 CPUs, xAPIC, SMEP, SMAP and UMIP, the LAPIC tick measured on the ACPI PM timer, a 32000 MiB frame pool;
- every boot service started, the shell too (PID 28);
- the boot stick on the first xHCI (05:00.3), the USB keyboard 1C4F:000E, the first NVMe disk (1ED0:2283), the log partition: each boot's log and hardware report were written.

**What did not:**
- **the screen:** the white boot lines showed, then the screen went black when the shell should have shown its green text, on boots 1–3 but not on boot 5 ([213-KRN-0098](../issues-done/213-KRN-0098-black-screen-when-the-shell-takes-it.done));
- **the keyboard:** on boot 5, with the shell on the screen, typing did nothing. The low-speed USB keyboard 1C4F:000E was found and its boot reports reach `usb_host` on the first xHCI (a first report is logged on boots 1–3), but no key reached the shell (requests-DRV.md);
- **sound:** `audio_gw` took the GPU's HDMI controller (05:00.1, codec 1002:AA01, no output path), not the analog one (05:00.6, 1022:15E3), which it did not try;
- **the second xHCI** (05:00.4) and **the second NVMe disk** (04:00.0, 1F40:1202) have no driver;
- **network:** a Realtek RTL8168 Ethernet card (10EC:8168) and an RTL8852BE Wi-Fi card (10EC:B852, its Bluetooth on USB as 0BDA:B85B) have no driver.

## Plan

1. The black screen first: [213-KRN-0098](../issues-done/213-KRN-0098-black-screen-when-the-shell-takes-it.done).
2. Every xHCI controller: [213-KRN-0099](../issues-done/213-KRN-0099-a-usb-host-for-every-xhci.done) (`init`) with the drivers track's `usb_host`.
3. The drivers track's part, asked in [requests-DRV.md](requests-DRV.md): the analog HDA codec, the RTL8168 Ethernet card, the second NVMe disk.
4. Runs without a person at the machine: one boot of MIND Core from Ubuntu and back ([000-KRN-0124](000-KRN-0124-switching-between-linux-and-mind-core.md)), and a restart after a freeze by the FCH's watchdog ([213-KRN-0125](213-KRN-0125-the-amd-fch-watchdog.md)).
5. Each run's evidence is for this machine and this build only (MC-12.1).

## The next runs (the maintainer, 2026-10-25)

- **The medium:** MIND Core boots from a USB stick the maintainer attaches. Linux stays on its NVMe disk, and switching is by `BootNext` ([000-KRN-0124](000-KRN-0124-switching-between-linux-and-mind-core.md)).
- **Neither internal NVMe disk is ours to write.** Nothing writes either, from Linux or from MIND Core.
  - **Which is which** (corrected 2027-01-01 from MOB's audit of 2026-12-14; this line had the two systems the other way round): the Netac at 04:00.0 (1F40:1202) holds the Ubuntu root, the Patriot at 01:00.0 (1ED0:2283) the Windows layout ([the audit](../issues-audit/2026-12-14-ryzen-hardware-audit.md#disks-and-tpm)).
  - **Named by PCI function, model and partitions, never by number:** Linux called the same Netac `nvme1n1`, then `nvme0n1`, then `nvme1n1` over three starts of one day.
  - The Windows disk's one possible use is to debug reading a Windows file system, read-only, should such a task be recorded.
  - What the code does today: `vfs_server` mounts only the boot volume the bootloader named, the log partition on the same disk, a `MIND MODELS` volume read-only and the RAM disk. Another disk's sectors are read only to find the boot volume. The block store refuses a medium that is neither blank nor its own.
- **The order:**
  1. the network, Wi-Fi (RTL8852BE, [213-DRV-0032](../issues-done/213-DRV-0032-rtl8852be-wifi.done)) and the wired card (RTL8168, [213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md));
  2. the screen, the mouse and the keyboard, checked as they are now ([213-KRN-0098](../issues-done/213-KRN-0098-black-screen-when-the-shell-takes-it.done) for the screen);
  3. Bluetooth after these ([700](700-bluetooth.md)).
- **Who:**
  - `EFF`, and the session that debugged Wi-Fi on the MacBook Pro, connect `effector485` (MIND Link, [800](800-mind-link.md)) to this machine;
  - that gives a path that does not depend on the network, to debug the wired and the wireless network for the Effector server's work;
  - the maintainer says when it is ready.
- **Switching to MIND Core** (the maintainer's word, 2026-10-25): the kernel session sets `BootNext` to the stick with `scripts/boot_switch.py` as root and reboots, and uses root for nothing else, once the maintainer says the stick and `effector485` are ready. Each run is recorded in docs/effector.md, section 6. While the machine runs MIND Core it runs no gate: the gates go to i9 and PCU.

## What is left (2026-11-25)

The maintainer (2026-11-25): «закончить с поддержкой аппаратных устройств на Ryzen». Against the acceptance criteria below:
- **Done:** the shell on the screen ([213-KRN-0098](../issues-done/213-KRN-0098-black-screen-when-the-shell-takes-it.done)); the first NVMe disk and the log partition; both xHCI controllers ([213-KRN-0099](../issues-done/213-KRN-0099-a-usb-host-for-every-xhci.done)); the screen mirrored on the second output ([213-KRN-0272](../issues-done/213-KRN-0272-a-second-screen-for-the-compositor.done)).
- **Done since (2026-11-26):** the keyboard, [213-DRV-0061](../issues-done/213-DRV-0061-the-ryzens-usb-keyboard.done), closed on the maintainer's word that every keyboard at hand types.
- **Done since (2026-11-26):** the Wi-Fi's bring-up, [213-DRV-0032](../issues-done/213-DRV-0032-rtl8852be-wifi.done): joined and carrying the machine's releases; what is left of it is in the tasks of the next list and in 174-DRV-0109.
- **Left for the criteria, `DRV`'s:**
  - the second NVMe disk, [213-DRV-0060](../issues-done/213-DRV-0060-the-ryzens-second-nvme-and-its-analog-sound.done). Its other half, the analog sound, was heard on 2026-11-13 (that issue's Progress).
- **Left for "each finding a closed task", `DRV`'s:**
  - the wired card: [213-DRV-0031](213-DRV-0031-rtl8168-wired-network.md);
  - Wi-Fi: [0033](../issues-done/213-DRV-0033-rtl8852be-firmware-and-probe.done), [0087](213-DRV-0087-rtl8852be-on-5-ghz.md), [0090](213-DRV-0090-the-receiver-goes-deaf-on-a-busy-channel.md), [0091](213-DRV-0091-the-firmware-told-of-the-link.md), [0102](../issues-done/213-DRV-0102-rtw89-wifi-detection-floor.done) and [0104](213-DRV-0104-the-sends-answer-the-drivers-side.md);
  - the second output: [213-DRV-0078](../issues-done/213-DRV-0078-a-display-driver-for-the-ryzens-radeon.done) and the tasks split from it.
  - `DRV` is asked (2026-11-25) which of these close 213 and which go on under [174](174-full-use-of-pc-hardware.md).
- **Left, the kernel session's,** each waiting for one run on the Ryzen from `main`:
  - [213-KRN-0122](213-KRN-0122-platform-power-policy-for-the-wlan-device.md), [0123](213-KRN-0123-the-rtl8852be-radio-endpoint.md), [0125](213-KRN-0125-the-amd-fch-watchdog.md), [0273](213-KRN-0273-the-second-screen-stretched.md) and [0278](213-KRN-0278-the-second-screens-lines-refill-and-a-host-case-for-a-second-offer.md);
  - [000-KRN-0124](000-KRN-0124-switching-between-linux-and-mind-core.md) and [000-KRN-0276](000-KRN-0276-late-ends-of-timed-waits-counted.md);
  - [550-NET-0061](550-NET-0061-a-restarted-radio-gets-its-country-again.md), [801-NET-0093](801-NET-0093-a-send-that-stops-says-which-side-holds-it.md), [0094](801-NET-0094-wlan-picks-up-the-radios-frames-without-its-idle-wait.md) and [0095](801-NET-0095-a-busy-radio-loses-no-frame.md).
- **Later, by the maintainer's order:** Bluetooth ([700](700-bluetooth.md)).

## Acceptance criteria

The shell shows on this machine's screen; its keyboard, its first NVMe disk and its log partition work; sound plays through its analog output; each finding above is a closed task or a numbered one.

## Related

[211](211-intel-pc-from-a-sata-ssd.md) (the first real x86 PC), [214](214-intel-core-i5-pc.md) (an Intel PC run with the same build), [174](174-full-use-of-pc-hardware.md) (the PC's hardware, AMD included), [requests-DRV.md](requests-DRV.md).
