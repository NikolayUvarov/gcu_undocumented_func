# 100005-MOB-0068 — POCO C40 enrolled SD with touch and optional WCN

**Type:** boot · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** KRN review and physical checks · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.12, MC-12.1, MC-12.3

## Problem

The panel profile can start the touch controller. The separate paired profile can prepare private WCN input. The owner needs both in one independent SD start and a physical recovery path.

## Plan

- Combine only the read side of the touch profile with the private WCN profile. Keep all previous profile pins. Verify the release artifacts before any radio startup. Keep enrollment and firmware installation outside the combined build.
- Use the existing pinned EFI loader and handset commitments. Keep the eMMC pair in reserved RAM, retain the two manual recovery buttons and allow SD startup when either optional input is unavailable.
- Exercise USB, local, touch and WCN handoffs on the generated tree and test missing firmware, register boundaries and recovery.

## Acceptance criteria

- Reproduce earlier pins. Test the combined tree and verify the private build has neither the file installers nor a general USB diagnostic or internal reader.
- Check the combined profile on the selected handset with the reviewed init. Verify touch, the exact radio grants and cleanup, independent A/B restart and manual recovery. Wireless association and Effector update remain separate checks.

## Related

[Paired WCN](100005-MOB-0064-poco-enrolled-wcn.md) · [Touch](100005-MOB-0066-poco-enrolled-touch.md) · [Release files](../issues-done/100005-MOB-0067-poco-radio-files.done) · MOB-0069

## Progress on 2026-12-15

The six earlier profiles reproduced their pins. At `c31d9fa30` all 44 host tests and both DT checks passed. The combined DTB exercised eight combinations of local or USB, panel present or absent, WCN input present or absent, with the MOB-0069 parser. An owner-only build reproduced the expected unbound template. Both GPT snapshots passed their header and partition table CRC checks, with 60 entries of 128 bytes.

The paired profile prepares the modem before EFI chooses a slot. A failed trial may start the fallback during this same boot. Both slots therefore need the mapped-input cleanup in MOB-0069. The earlier slot 10 lacks that path. A reset before cleanup or an unmappable region remains a limitation.

### Both SD slots prepared, 2026-12-15

The physical handset confirmed 12 B (sequence 32) and 14 A (sequence 35), both built with the cleanup from 7e6fbc748. See MOB-0069 at df0a8910f. Both use the passive SD power diagnostic. Neither provides a station endpoint. The WCN images match and the init images agree apart from build identity and LLVM symbol names. The test handset still uses the MOB-0067 bootloader at this point. KRN review and the combined hardware check remain open.

For this profile select `--sd-wcn-touch` in place of `--sd-wcn` in the owner-bound instructions in [the bootloader guide](../tools/jr510_uboot/README.md#owner-bound-wcn-input-on-enrolled-microsd-100005-mob-0064). Both require the same trusted EFI root and private binding. Install the verified panel and radio files separately on the enrolled card first. No installer is present in this profile. The paired model, the SD handoff checks and the WCN tree check passed again on the private build directory before hardware use.

### First combined boot, 2026-12-15 UTC

After the MOB-0068 bootloader was installed on the enrolled phone, release 14 A started, the USB relay reached Effector and init reported zero refused nodes, SSI1 and GPIO present, DSI absent. The first touch arrived at 84.628 s. The Power hold opened the shell menu, but the physical display stayed dark. See [MOB-0070](100005-MOB-0070-poco-panel-backlight.md). The earlier MOB-0067 boot also lacked DSI and had visible output, so the missing grant alone does not explain this.

The passive UZ diagnostic consumed the private input, reached WMI READY and counted nine BSS, including eight WPA2 CCMP candidates. The channel 8 power query reported ZeroTail (112/100, tag 0/0), TX/RX 0/0, mask 1, max 5 and STATS HalfDbm(10)/240. The diagnostic stopped successfully. No association or IP exchange over Wi-Fi was tested. USB remained the Effector transport.
