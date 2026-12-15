# 100005-MOB-0061 — POCO C40 signed trial on removable microSD and return to Effector

**Type:** boot, tooling · **Owner:** MOB, delegated init and RTC blockers only · **Priority:** P1 · **Status:** in progress · **Blocked by:** JR510 trial accounting and confirmation (100005-MOB-0056) · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-9.1, MC-9.3, MC-12.1, MC-12.3

## Problem

[The wired Live test](../issues-done/100005-MOB-0060-poco-usb-net.done) reached Effector but had no writable slot and lost agent state after reset. Ordinary JR510 U-Boot cannot write a trial counter.

## Plan

Keep a separate opt-in U-Boot build with the sole removable host at 0x34456000. Keep the normal build read-only. Bind a fresh trusted host seed to the card's root EFI loader, deliver current UTC for this boot and arm a return to stock fastboot. Use the MIND slot layout on a dedicated removable test card. Keep the normal Android B slot and internal data partitions out of the test.

## Acceptance criteria

- Check both loader variants. On the card variant reject a mismatched root loader. Fresh host time applies only to the volatile clock on the selected JR510 bench.
- Verify the boot volume, log and inactive slot, local update consent, agent identity and owner-signed discovery. Have the server deliver a signed release to the handset through the native gateway.
- Check the record on disk, the trial boot, health confirmation, version and final acknowledgement on the same endpoint. Also test a failed trial and fallback. Record wired tests separately from Wi-Fi.

## Progress

Both U-Boot variants matched their pins on LEG9. Only the bench build enables writes and its device tree contains one SD host. The handset booted a staged Live volume with that build in mob61-fw01 and returned to stock fastboot. The saved log covered U-Boot only. The tools passed 22 local cases at fe81121e2.

The sole removable MIND FAT was copied and compared with the old factory image. Six changed sectors held the Windows volume metadata and its allocation entries. Both metadata files were preserved and the candidate passed the offline FAT check. The operator tool checks a snapshot before replacement, writes changed blocks in reverse order, reads them back, then rescans and compares the partition. It does not provision the MBR, log, store, internal eMMC or Android B. The test starts with 2ba7e8d68 (version 1). The server accepted the 38,954,399-byte, development-signed AArch64 bundle for 08762f7b6 (version 2, SHA-256 c0f166e3cc04611abeb7fd621317d5c4c1550c27dab7a89bd230fa60ac50ea18). Upload to the server alone does not establish any phone update.

In mob61-sd04 the complete original FAT matched the snapshot. Five blocks differed. Their readbacks and the complete post-rescan 1,032,129-sector FAT matched the candidate (SHA-256 c106f9cbd8dfea39b22cd6eb02d5140f1aefcb2a0a73c4b1f7d2935253ce8901).

## Related

[Effector](100005-MOB-0048-poco-effector.md) · [Discovery](100005-MOB-0055-poco-discovery.md) · [Trial accounting](100005-MOB-0056-poco-trial.md)
