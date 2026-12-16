# UN-F9B: an Intel N95 touch-screen PC, surveyed for a MIND Core second boot

**Status:** survey only (2026-12-16). Nothing has been written to this machine, and MIND Core has not run on it.

**Why:** the maintainer proposed on 2026-12-16 to move the hardware work that ran on the Ryzen to this machine. It has a built-in touch screen. He asked whether Windows' disk can be resized so that MIND Core OS can be installed as a second boot system.

**Source of every fact below:**
- read-only PowerShell runs through the machine's Effector agent (`UN-F9B_cf9474974384484d84e72cd10`, agent 1.2.0.166, Windows service) on 2026-12-16 at about 15:10 UTC: `Get-CimInstance`, `Get-Disk`, `Get-Partition`, `Get-Volume`, `Get-PartitionSupportedSize`, `Get-BitLockerVolume`, `Confirm-SecureBootUEFI` and `Get-PnpDevice`;
- MIND's driver coverage comes from `git grep` over `origin/main` at `e7bbd79d1`. It shows where code exists, not that it works on this machine.

## The machine

| Item | Value |
|---|---|
| SMBIOS | "Default string" for maker, model and board; BIOS `F9B_D4_800P_C5`, 2024-07-23 |
| CPU | Intel N95 (Alder Lake-N), 4 cores, 4 threads |
| Memory | 15.8 GB |
| Firmware | UEFI; **Secure Boot off** |
| OS | Windows 11 Pro 10.0.26300 |
| Panel | integrated `JDI0000`, 800×1280 (portrait), about 10×16 cm, on Intel UHD Graphics `8086:46D2` |
| Network | Ethernet on the LAN was disconnected on 2026-12-15. Wi-Fi was off until the maintainer turned it on on 2026-12-16; the agent came back at 15:09:47 UTC. |

On 2026-12-15 the machine served as the AZS-avatar kiosk, with Ethernet `10.42.0.152` through the Ryzen's shared connection `10.42.0.1`. That project may still rely on it.

## Disks

| Disk | Device | Size | Layout | Partitions |
|---|---|---|---|---|
| 0 | YSIM512-P130, SATA (AHCI `8086:54D3`) | 476.9 GB | GPT, boot and system | P1 EFI 100 MB (offset 1 MiB); P2 MSR 16 MB; P3 `C:` NTFS 475.68 GB, 430.1 GB free; P4 Recovery 1.14 GB at the end |
| 1 | KINGSTON SNS4151S316G (16 GB SATA SSD) in a JMicron `152D:2329` USB enclosure, behind a `1A40:0201` hub | 14.9 GB | MBR | `D:` "MIND CORE" FAT 0.5 GB; `E:` "MIND LOG" FAT 64 MB; a third partition of 0.12 GB |

- Disk 1 is the MIND disk that ran in the Ryzen (the maintainer's word). It carries the Ryzen's MIND identity (agent `mind_bc5d2f3b851df7a6`, "mind-ryzen").
- `C:` can shrink to as little as 69 GB (`Get-PartitionSupportedSize`), so up to about 400 GB could be freed.
- BitLocker: `C:` and `E:` are FullyDecrypted, protection off.
- The Recovery partition sits after `C:`, so space freed by shrinking `C:` lies between `C:` and Recovery.

## Devices, and what MIND Core has for them

| Device | ID | MIND Core on `main` |
|---|---|---|
| Wi-Fi | Realtek RTL8821CE, PCI `10EC:C821` | `rtw88_wifi`, see [hwdocs/rtl8821ce.md](../../hwdocs/rtl8821ce.md) |
| Bluetooth | Realtek, USB `0BDA:C821` | `bt_host` (rtl), `bt_hci`, see [hwdocs/rtl8821c-bt.md](../../hwdocs/rtl8821c-bt.md) |
| Ethernet ×2 | Realtek RTL8125 2.5GbE, PCI `10EC:8125` rev 05 | **none** (only the RTL8168 family, [hwdocs/rtl8168.md](../../hwdocs/rtl8168.md)) |
| Graphics | Intel UHD `8086:46D2` | the firmware's GOP framebuffer, as on every x86 machine. The panel is portrait, 800×1280 |
| Touch screen | Goodix `GDIX1002`, HID over I2C on Intel Serial IO I2C (`8086:54E8`/`54E9`/`54EB`) | **none**: no x86 DesignWare I2C driver, no I2C-HID, no Goodix |
| Accelerometer | Memsic MXC6655, ACPI `MXC6655` (I2C) | a chip driver exists for the POCO (`jr510_accel`); none for x86's I2C |
| Audio | Intel HDA `8086:54C8`, Realtek ALC269 codec `10EC:0269` | `audio_gw` (HDA) |
| USB | xHCI `8086:54ED` (USB 3.1) | xHCI |
| SD card | Intel SDHCI `8086:54C4` | none for x86 (sdhci code exists only for the POCO) |
| Buttons | Intel HID event filter `INTC1070`, `INTC816` collections, ACPI power and sleep buttons | ACPI power button only. The Intel HID buttons have no driver |
| Battery, charger | ACPI control-method battery `PNP0C0A`, AC adapter `ACPI0003` | **none** |
| Sensors hub | Intel ISH `8086:54FC` | none |
| Others | LPSS UART `54A8`, SPI `54AA`/`54AB`, GPIO `INTC1057`, MEI `54E0`, thermal zone | not surveyed for MIND |

The DEXP machine running MIND (`mind-n100`) is also Alder Lake-N, so its PCH devices (`54xx`) are likely the same family. This is an expectation, not a test.

## A second boot: options (a plan, not a result)

1. **Boot MIND from disk 1, as it is.** Nothing on Windows' disk changes. Choose the USB disk in the firmware's boot menu, or put it first in the boot order. Caveat: the disk carries the Ryzen's identity, so its Effector agent would report this machine as "mind-ryzen". Writing it again for this machine is the maintainer's act.
2. **MIND on the internal disk, beside Windows.**
   - Shrink `C:`, for example by 64–128 GB.
   - Create MIND's partitions in the freed space: its own FAT boot volume (MIND's volume is 0.5 GB, larger than Windows' 100 MB EFI partition), its log volume and its slots.
   - Add a UEFI boot entry for MIND's loader on its own volume.

   Windows' EFI partition, MSR, Recovery and `C:`'s data stay untouched. Secure Boot is already off, and BitLocker is off, so no key is needed. Every write here is the maintainer's act.

## What MIND lacks on this machine

- the touch screen: DesignWare I2C, I2C-HID and the Goodix report;
- Ethernet: an RTL8125 driver;
- the battery and charger: ACPI control-method battery;
- the Intel HID buttons and the volume keys;
- the accelerometer on x86 I2C;
- SDHCI on x86;
- a portrait panel turned to landscape.
