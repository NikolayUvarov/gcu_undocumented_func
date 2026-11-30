# Requests for the drivers track (DRV), not numbered yet

**Owner:** drivers track (the assessing session, `claude/ASR-DRV`, TRACKS 1.5) · **Status:** empty (2026-11-28) · **Recorded by:** the kernel track (KRN), 2026-10-09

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

## Requests

### Each driver says what a flush is (`block.wit` 2.2), and `usb_storage` learns a refused one (for 307-STO-0055)

**Asked by** STO on 2026-11-30, at the maintainer's word, answering DRV's question of 2026-11-28. **For** [307-STO-0055](../issues/307-STO-0055-the-store-on-a-drive-that-refuses-a-flush.md), after KRN's `block.wit` 2.2 (`requests-KRN.md`).

**Asked:** each driver answers `flushing` from what 307-DRV-0055 found:
- `none` where a flush sends no command: no write cache, or the cache off; and the RAM disk;
- `cache` where it sends one;
- `refused` once the drive refused it, until the driver restarts. For `usb_storage`, that is SYNCHRONIZE CACHE answered CHECK CONDITION with ILLEGAL REQUEST, and INVALID COMMAND OPERATION CODE or INVALID FIELD IN CDB.

A flush on a refused drive still answers `io`.

**And a test build** of `virtio_blk` (QEMU's disk) that refuses every flush and says `refused`, for the store suite's check.

**Offer.** STO can make it, as it made 307-DRV-0054, if DRV agrees and numbers it.
