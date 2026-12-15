# 100005-MOB-0069 — Keep POCO C40 touch input during the station trial

**Type:** integration · **Owner:** MOB (delegated KRN blocker for review) · **Priority:** P1 · **Status:** in progress · **Blocked by:** 100005-MOB-0068 for radio handoff, 100005-MOB-0057 for transmission and KRN review · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

The verified SD touch release and the passive Live WCN release have different image tables. Substituting either loader alone could leave a handset without input or a usable trial slot.

## Plan

Share a single loader, kernel and init profile. Check the signed slot before transfer. Keep the touch and radio device tree predicates independent and retain USB recovery.

## Acceptance criteria

- Check the exact service order, both drivers and station opt-in on a clean signed build. Reject a mixed release.
- Exercise combined discovery and service order with radio authorization present and missing.
- On an enrolled phone record input, USB fallback and the radio outcome on the same boot. Record a Wi-Fi success only after a confirmed server contact over that interface.

## Progress on 2026-12-15

- At `cfc1f92c2`, the AArch64 panel and station release passed 278 host cases, six signed slot tests and four-CPU normal QEMU. With AAVMF the pinned root loader booted release 11, including a run that confirmed. An interrupted trial and a corrupted `wcn_wifi.elf` independently returned to release 10. The FAT check passed.
- On the enrolled handset, the MOB-0067 installer verified three files on the card. The phone restarted on the same card into release 10 B. Effector then applied release 11 A via USB, confirmed at sequence 29 with B retained. Button and panel polling returned. Without the paired U-Boot handoff the WCN driver correctly reported NO DEVICE. Wireless operation is unverified.
- A second slot must also clear the private input. The explicit SD diagnostic checks channel 8 after a passive survey and reports power fields separately for the bounded ring. It has no station endpoint. Keep the paired boot profile withheld until both slots support cleanup.

### Two confirmed SD releases with the cleanup path (2026-12-15)

- The enrolled phone accepted 12 B (`56747c45f`, BOOT1 sequence 32) then 14 A (`038bfac02`, BOOT0 sequence 35, B fallback). Release 13 was checked locally and superseded before deployment. Effector reported exit 0 for 14 at 20:42:08 UTC. The phone recorded its own confirmation at 36.980 s. USB returned through the bench relay. The bootloader remained the MOB-0067 profile. PMIC keys poll every 20 ms and Novatek every 10 ms at 720 by 1650, without DSI. See [MOB-0062](100005-MOB-0062-poco-key-menu.md) for the separate desktop checks.
- Both slots include `7e6fbc748` and use the standalone `sd-power8` diagnostic with USB networking. The WCN binaries match, and the init binaries differ only in the build revision and LLVM symbol suffixes. This addresses the earlier fallback prerequisite for the paired boot check. It does not cover reset before cleanup or mapping failure. The boot log still says NO DEVICE without the paired handoff. Neither slot exposes a Wi-Fi station endpoint.
- On `038bfac02` after fast-test 5ecca73c6, 280 checks passed in 18 host suites. Both normal four-CPU QEMU runs passed (AArch64 and x86-64). In AAVMF with the pinned SD root, the trial of 14 over 12 booted. An unconfirmed trial and a modified WCN image each fell back to 12. The disposable FAT volume passed fsck. The AAVMF slot order is separate from the physical card.
- Gaps in the server heartbeat during synchronous staging remain with EFF (requests-EFF.md and message 6050c315a). Confirm the boot record and the operation result before repeating a write.

### Channel 8 timing on the paired phone (2026-12-15 UTC)

With the paired MOB-0068 loader and release 14 A the POCO logged USB service, touch, the Power menu event and passive WMI operation on the same boot. The panel stayed dark (MOB-0070). The UZ survey reported nine BSS and eight WPA2 CCMP candidates. After the explicit 2.4 GHz stream record in 1cffbb203, the radio still returned zero configured TX/RX streams and the same empty TPC tail (112/100, tag 0, no rates, no chains). The VDEV mask is 1 and its maximum is 5 dBm. The separate 240-byte PDEV statistic reports 10 half-dBm. This agreement does not supply the missing table. STOP succeeded. Effector stayed on USB.

The next passive probe changes one timing variable. It requests 120 ms of sleep between VDEV_START confirmation and the single TPC request and records elapsed milliseconds. Compare the logged wait and reply with the immediate query. Keep the same UZ policy, firmware, ACK state, statistics fallback and stop checks. The join path does not wait or use PDEV statistics.

### First signed timing trial, 2026-12-15 UTC

Release 15 (1f4555847, fast-test 60589b968) passed 284 cases in 14 host suites and 38 bootloader cases, signature and slot checks, and normal four-CPU QEMU on AArch64 and x86-64. AAVMF booted the test slot, rejected an unconfirmed trial and a separately altered radio payload, selected 14 after each failure and passed fsck. At 21:44:19 UTC the server completed the update over USB. The physical card recorded BOOT1 sequence 38, B confirmed, A fallback. On release 15 the modem returned a valid DMS address but reached the ten-second WaitMac deadline. The later settling check never ran. Do not count this as a second channel sample.

The camera recorded text during U-Boot and early MIND init, then darkness. The key driver had no DSI page. The compositor reported nonblack pixels at 4.742 s. Shell output and the first RPM votes were very close together. The next diagnostic defers W4 for six seconds only on the enrolled private power check and logs MAC timeout counters. It makes no change to the modem protocol, deadlines or station policy. Check the recording against the new log before assigning a cause.

## Related

[Touch](100005-MOB-0043-poco-c40-wm-at-start-and-touch.md), [station service](100005-MOB-0065-poco-station-service.md), [WCN init](100005-KRN-0383-poco-wcn-init.md), [independent boot](../issues-done/100005-MOB-0063-poco-independent-boot.done).
