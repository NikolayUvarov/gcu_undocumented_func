# 100005-MOB-0061 — POCO C40 signed trial on removable microSD and return to Effector

**Type:** boot, tooling · **Owner:** MOB, delegated init and RTC blockers only · **Priority:** P1 · **Status:** in progress · **Blocked by:** mismatched-loader test and autonomous startup (100005-MOB-0063) · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-9.1, MC-9.3, MC-12.1, MC-12.3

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

## Physical update results (2026-12-15 UTC)

POCO C40, JR510, stock boot A with the separate SD-capable bench U-Boot, dedicated microSD and the host USB Ethernet relay. Development signing keys, owner-authorized maintenance and remote-update. The same agent identity survived all three restarts. Only the initial MIND FAT was provisioned from the host. The handset received each subsequent bundle through the pinned Effector connection. Every reset still passed through stock fastboot and a host handoff of the root loader digest, entropy and UTC.

| MIND transition | Receipt and verification |
| --- | --- |
| 1 A to 2 B | The handset checked offer 2. The server accepted the trial heartbeat at 5.388 s. The updater recorded BOOT1 sequence 4 confirmed at 6.814 s. The agent logged success at 24.321 s then returned expired at 24.723 s. The server's failure is genuine as a reporting error. The installation was not repeated. |
| 2 B to 3 A | cc2313fa4 includes the EFF candidate 446f439f0. The relay process ended during transfer. After the operator restarted the relay, the same operation continued. With the default queue lifetime the server returned completed, exit 0, `updated 3, slot A confirmed`. BOOT0 sequence 7 was confirmed at 6.506 s. No claim about the exact HTTP resume offset on this physical run. |
| 3 A to 4 B | Release 0ca15e553, 38,956,119 bytes. The server queued at 17:17:49 UTC, started at 17:17:51 and set queue expiry to 17:18:19. The server confirmed the heartbeat at boot time 19.787 s. BOOT1 sequence 10, fallback A, zero tries, confirmed at 21.540 s. Completed at 17:22:29 UTC with exit 0 and `updated 4, slot B confirmed`. The handset logged the accepted result at 29.089 s. |

The short queue lifetime was the same as in the failed report from 1 to 2. The last two builds are on the separate EFF integration bench branch. The MOB-only branch does not include the other track's admission-time change. At cc2313fa4, 7 agent update and 26 session host cases passed along with four-CPU AArch64 QEMU effector-update. The 26 JR510 tool tests passed on 872e2db58. A deliberate relay child exit on the final boot was followed by a new process on the same device. TLS reconnected at 77.078 s after a close at 75.841 s. A further attached session returned a verified 30,348-byte ring.

### Refused boot and return to B (2026-12-15 UTC)

The agent on 4 B received development release 5 and restarted after staging. In mob61-boot05 the host delivered the pinned EFI digest, fresh entropy and time, but the USB relay stayed down. The screen showed the trial on A. The phone returned to stock fastboot 662 seconds after the host started the run. The host started the card again in mob61-back04 and restored the USB relay. It did not select the slot, edit a record or write an image.

At 17:53:25 UTC the original update ended with exit 1 and `fell-back`. The subsequent 22,970-byte ring matched the server artifact digest. It showed B running version 4, A unconfirmed, the retained refusal of version 5 after 600 seconds without an accepted heartbeat, and no kernel fault or watchdog restart. A subsequent log request worked. This exercises the handset's selection and reporting of the fallback on a writable SD card. Booting without the host remains [separate](100005-MOB-0063-poco-independent-boot.md).

Open: mismatched-loader refusal on hardware, wireless operation and the [heartbeat request](requests-EFF.md#poco-c40-update-heartbeat-while-receiving-and-staging-mob-2026-12-15). The card's fixed metadata fixture remains at version 2 and is correctly refused as older after later uploads. It is not a live release feed.

## Related

[Effector](100005-MOB-0048-poco-effector.md) · [Discovery](100005-MOB-0055-poco-discovery.md) · [Trial accounting](100005-MOB-0056-poco-trial.md)
