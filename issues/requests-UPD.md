# Requests for the update track (UPD), not numbered yet

**Owner:** update track (the kernel session) · **Status:** A733 recorder pending, POCO trial accounting accepted per 9e8438f4c. Paired POCO readback and discovery requests remain below on the test branch. Earlier requests (MOB's POCO retention, 2026-12-25, became [100005-UPD-0064](../issues-done/100005-UPD-0064-a-kept-release-with-a-lost-file-is-put-again.done); STO's two of 2026-12-21 became [801-UPD-0065](801-UPD-0065-a-store-that-does-not-answer-never-holds-the-updater.md) and [310-UPD-0066](310-UPD-0066-no-unattended-update-that-changes-the-stores-layout.md) on 2026-12-25; MOB's release retention after a quota refusal, 2026-12-13, became [351-UPD-0061](351-UPD-0061-the-running-release-kept-after-a-quota-refusal.md) (2026-12-13); the updater's fetches through the proxy, 2026-12-12, for 104000, became [104000-UPD-0059](104000-UPD-0059-the-updaters-fetches-through-the-proxy.md) (2026-12-12); DEV's application package bounds and streamed install, 2026-12-11, for 264, became [264-UPD-0058](264-UPD-0058-large-application-packages.md) (2026-12-12); APP's client that may only read the updater's state, 2026-11-21, became [100003-UPD-0052](100003-UPD-0052-the-updaters-reading-badge.md) and [100003-KRN-0291](100003-KRN-0291-a-reading-client-of-the-updater-for-programs.md) on 2026-11-28; STO's releases kept in the block store, 2026-11-08, became [351-UPD-0033](../issues-done/351-UPD-0033-the-updater-keeps-its-releases-in-the-store.done), made by STO) · **Recorded by:** the tools track (APP), 2026-10-28

The update track numbers its own tasks (`NNN-UPD-MMMM`), so requests from other tracks wait here. The update track turns each into a task and removes it from this file. The file is kept while empty because other issues link to it; a new request goes below this line.

Taken (2026-10-30): the updater refusing every call that lends a buffer, for 351-APP-0029, went into [751-UPD-0032](751-UPD-0032-install-a-developers-release-from-the-gateway.md), whose install calls needed the same. The updater receives into slot 9 since 6a7ca80d on the kernel session's branch.

## Native A733 recorder package and rollback (2026-12-14)

Roadmap H / 205 and the application delivery work, MC-12.1 and MC-12.3. Please provide a small, reproducible acceptance test for an independently built AArch64 app on the Live image. The external recorder 0.1.12 ships a signed directory containing a GNU/Linux executable with PT_INTERP `/lib/ld-linux-aarch64.so.1`. Its signature and ABI label do not demonstrate execution on the target. The external application team will replace that binary with a native libmind entry point.

- Document the matching toolchain, package and grant validation for the chosen image, key enrollment for a developer test and a supported way to run, stop, relaunch and recover the package. Verify that an unsuitable binary fails with a clear reason before activation. Test tampered files, missing grants, restart and rollback without overwriting a working installation.
- Establish how a supervised service and distinct camera workers obtain separate grants after explicit approval, how denial is reported and which startup choices persist on Live versus installed media. Separate application signing from optional device-bound licensing. Identify an available stable identity and protected per-app secret mechanism or mark each unavailable. No real credentials or production keys in fixtures.
- Deliver a minimal native start log, a denied-start log and an offline reboot or documented persistence blocker. Coordinate with MOB and STO. The Linux demo is reserved. Use models and a disposable environment first.

## POCO C40 trial accounting on microSD (MOB, 2026-12-15)

For 100005-MOB-0041, 100005-MOB-0045 and 100005-DRV-0146. Roadmap H / 100005 and [slot trials](../docs/update/slots.md), MC-12.1, MC-12.3 and MC-12.4.

The bench currently starts a Live volume from vendor_boot_a. The separate microSD has a root-layout AArch64 volume, log and store partitions. U-Boot read BOOTAA64.EFI, kernel.elf and init.elf directory entries on partition 1. Both MIND/BOOT records were absent. The read-only JR510 build explicitly refuses MMC_WRITE and FAT_WRITE. Even a pre-provisioned signed A/B image would have to count a trial before booting it (`bootloader/src/main.rs`, CANNOT RECORD THE TRY). A runtime mmc-write grant does not supply this pre-boot operation.

Please number the UPD part or point to the existing owner. Confirm the supported pre-boot record write contract and add a regression for the Effector update path with read-only EFI media. It should report that a trial could not be counted, keep the confirmed slot bootable and never report successful activation. Include a writable removable-media case that stages a signed release, counts a try, confirms health and rolls back after a failed trial. Coordinate the EFI boundary with KRN. MOB owns the JR510 transport and real-device checks. No writes to internal eMMC, no change of the Android active slot and no weakening of the read-only diagnostic profile are requested.

## POCO C40 update miscompare in a resumed application (MOB, 2026-12-15)

For 100005-MOB-0048 and 100005-MOB-0043, roadmap H / 100005, MC-9.1 and MC-12.1. Please distinguish a short read, read error, size mismatch and digest mismatch in the slot verifier. Keep the existing refusal and the active slot intact. Reproduce in a host test with an older 806064-byte file and an unrelated 806376-byte replacement, including the fresh retry after truncation. Include a simulated read fault and a persisted wrong byte.

Physical test, JR510 microSD FAT16 via Effector over USB. Slot A 9 was current, B 7 was being replaced by 10. The first attempt reached file 125 of 133 after resuming voice.elf at byte 806064. The log ended with “voice.elf IS NOT AS THE MANIFEST LISTS IT” and “not staged: digest”. The local release blob matches its manifest and the server accepted its archive digest. The next attempt with the exact same archive reached B 10 and confirmed it on disk (BOOT1 sequence 26). Current logging cannot identify the cause. No evidence yet of permanent media damage.

## Paired POCO discovery after a signed bundle (2026-12-20)

For [100005-MOB-0055](100005-MOB-0055-poco-discovery.md), roadmap H /
100005, MC-7.5, MC-10.6 and MC-12.3. Please confirm or supply a
supported way to refresh just the owner-configured discovery catalog
on an enrolled development card after signed bundle updates. B115
is current, timestamp 100 is retained, the initial local fixture
still offers timestamp 2 and the cable source has 29. See the
[device log](../docs/boards/poco-c40-wifi.md#b115-second-handover-and-discovery-refusal-2026-12-20-utc).

Keep the source, channel, trust root, policy, rollback slot and
timestamp floor intact. Reject expired, older or mismatched inputs.
An interrupted refresh must not turn a stale or mixed catalog into
a positive result. A fresh check must distinguish current from newer
without staging, applying, restarting or accepting a caller-supplied
URL. No general file-write grant. If an existing supported workflow
meets these conditions, please point MOB to it for the hardware test.
