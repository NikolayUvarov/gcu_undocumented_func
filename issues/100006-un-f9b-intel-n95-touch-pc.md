# 100006 — UN-F9B, an Intel N95 touch PC: touch, battery, portrait screen and buttons, beside Windows

**Type:** porting (main task) · **Owner:** `MOB` (with `DRV` drivers) · **Priority:** P1 · **Status:** in progress (2026-12-17: surveyed; MIND booted once from a USB disk) · **Blocked by:** the child tasks' own blockers · **Roadmap:** H (real machines), G (mobile UI) · **Constitution:** MC-1.3, MC-1.5, MC-2.3, MC-7.1, MC-12.1, MC-12.3

## Problem

The maintainer moved the hardware work that ran on the Ryzen to UN-F9B on 2026-12-16. It is an Intel N95 (Alder Lake-N) PC with 16 GB of memory, Windows 11 on a 512 GB SATA disk, and a built-in 800×1280 portrait touch screen. It also has a battery and an accelerometer. He asked for MIND Core as a second boot system beside Windows, with about 64 GB for MIND for now (`C:` was shrunk by 64 GiB on 2026-12-16), and for work with the machine by direct connect.

The survey and the first MIND boot are in [docs/boards/un-f9b-intel-n95-touch.md](../docs/boards/un-f9b-intel-n95-touch.md). On 2026-12-16 an existing MIND image on a USB disk ran: screen (GOP), Wi-Fi RTL8821CE, Bluetooth 0BDA:C821, HDA audio with the ALC269, xHCI, SATA (GPT read, no Windows partition opened) and the PCH watchdog. Missing: touch, Ethernet, the battery, the buttons, the accelerometer, SD and the turned panel.

## Plan

Each step becomes its own task (`100006-TRK-MMMM`) when work starts:

1. **Touch:** the Goodix `GDIX1002` touch panel, HID over I2C on the Intel Serial IO (LPSS, DesignWare) I2C controllers `8086:54E8/54E9/54EB`, found from ACPI (the device's bus, address, HID descriptor register and interrupt GPIO), its reports turned into MIND's touch input. First task, `DRV`.
2. **Ethernet:** the two Realtek RTL8125 2.5GbE `10EC:8125`.
3. **Battery and charger:** the ACPI control-method battery `PNP0C0A` and AC adapter `ACPI0003`.
4. **Buttons:** the Intel HID event filter `INTC1070` (power, volume).
5. **Orientation:** the Memsic MXC6655 accelerometer on I2C (a chip driver exists for the POCO), and the 800×1280 panel shown in landscape (with KRN and APP's rotation).
6. **SD card:** Intel SDHCI `8086:54C4`.
7. **MIND beside Windows:** MIND's own GPT partitions and an installer into the free extent (asked of KRN and UPD on 2026-12-16 at `KRN/2026-12-16T1528Z-…` and its correction `…T1546Z-…`). Until then MIND runs from the USB disk by a one-shot UEFI BootNext. Windows stays the default and comes back on the next restart.
8. **Direct connect:** Effector's direct_v1 on the Windows agent (the server's issue 116, filed through the API as well) and in MIND's own agent (750-EFF-0046).

## How the machine is worked

- **Windows side:** Effector agent `UN-F9B_cf9474974384484d84e72cd10` (exec in PowerShell, read-only first). **MIND side:** agent `mind_70db4cee61e4a219`, `mind-n95`, activated by the maintainer.
- **A MIND boot:** `bcdedit /set {fwbootmgr} bootsequence {2d9eeb81-f957-11f1-8fc3-806e6f6e6963}` (the USB disk's `\EFI\BOOT\BOOTX64.EFI`), then a Windows restart. Back to Windows: MIND's `exec reboot`; the BootNext is one-shot.
- **Lock:** one agent at a time holds `~/.local/share/mind-bench/un-f9b.lock` on LEG9.
- **Never:** write Windows' disk (its EFI partition, MSR, `C:`, Recovery), the 64 GiB range, or the firmware.

## Acceptance criteria

- [ ] Touch works in MIND on this machine: taps and drags reach wm at the right place in the screen's orientation.
- [ ] Ethernet, battery, buttons, the accelerometer and SD have their tasks closed or explicitly deferred.
- [ ] MIND installs beside Windows without touching Windows' partitions (by hash), and boots from the internal disk.
- [ ] `docs/boards/un-f9b-intel-n95-touch.md` states what runs, with evidence, and what does not.

## Related

[docs/boards/un-f9b-intel-n95-touch.md](../docs/boards/un-f9b-intel-n95-touch.md) · [knowledge/16-effector-direct-lan.md](../knowledge/16-effector-direct-lan.md) · 213 (the Ryzen, whose work moved here) · 100005 (the phones' touch and rotation)
