# 100005-MOB-0041 — The POCO C40's own Wi-Fi: the integrated WCN behind the modem, what MIND needs, and the first probe

**Type:** research, porting · **Owner:** `MOB` · **Priority:** P1 · **Status:** in progress (2026-12-20, W8 wireless Effector log received) · **Blocked by:** [100005-MOB-0057](100005-MOB-0057-poco-station.md) for sustained Wi-Fi traffic and rejoin · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

**The maintainer** (2026-12-13): «На телефоне нам нужен в первую очередь рабочий wifi и модуль создания запросов фич от пользователя… чтобы уже сейчас можно было с телефона отправлять на сервер (наш сервер запросов) запросы и получать обновления» (on the phone we first need working Wi-Fi and the module for users' feature requests, so that requests can go to our request server from the phone and updates come back). Then: «нам нужно именно использовать чип телефона, без внешних устройств» (we must use the phone's own chip, with no external devices).

The request client `improve` (MIND Hub, `docs/hub/`) and the updater exist in MIND. The phone lacks a network. USB dongles and a USB gadget network are not the answer (the maintainer's decision); they stay at most a debugging aid.

This issue records what the phone's Wi-Fi is, what booting it takes, what MIND would need, and the staged plan. Nothing below is a guarantee of MIND (MC-12.3): it is what the sources say, and what is still unknown is named.

## The sources

- **The stock tree:** the base DTB in `vendor_boot` of MIUI V13.0.17.0.RGFRUXM (the fastboot ROM `frost-V13.0.17.0.RGFRUXM.tgz`, MD5 `f27c240d…07fa63a1`, on the maintainer's machine), read with a small FDT dumper.
- **The stock kernel modules:** the 185 files of the same `vendor_boot`'s ramdisk (LZ4 legacy, cpio), their names, `modules.load` and strings.
- **The stock firmware:** the ROM's `NON-HLOS.bin` (the `modem_a/b` partitions, FAT16, SHA-256 `dfe3a882…1707e743`), `jtee.bin` (`tos_a/b`, `dd3722a3…58f446d1`) and `rawprogram0.xml`; `super.img` was only scanned for names. These stay on the maintainer's machine (`~/.local/share/mind-bench/poco/rom-fw/`), never in the repository (AGENTS.md section 3).
- **Xiaomi's GPL kernel for frost** (`MiCode/Xiaomi_Kernel_OpenSource`, branch `frost-r-oss`): `drivers/soc/qcom/subsys-pil-tz.c`, `peripheral-loader.c`, `drivers/soc/qcom/icnss2/{main,qmi,power}.c`, `drivers/teei/300/tz_verifier/tz_verifier.c`, `drivers/soc/jlq/tz/jlq_tz_verifier.c`. Read for layouts and order only; no code is taken.

No new read of the phone was needed: the phone runs our U-Boot from `boot_a`, so Android (and adb) is not reachable without restoring the stock `boot_a`.

## What the Wi-Fi is

**The JR510's Wi-Fi is Qualcomm's integrated WCN of the WCN3990 family, whose firmware runs on the modem.** The JR510 carries Qualcomm's modem and connectivity IP (JLQ's "Qtang2" modem), and the stock kernel drives it with Qualcomm's own stack:

- **The node:** `qcom,icnss@2C800000` (`compatible = "qcom,icnss"`, which `icnss2` matches as **ADRASTEA**, the WCN3990 family):
  - the copy engines' window 0x2C800000, 8 MiB;
  - 12 copy-engine interrupts, GIC SPI 160–171;
  - `qcom,wlan-msa-fixed-region` → `wlan_msa@88700000` (2 MiB, no-map);
  - supplies `vdd-cx-mx` (PM6125 L8), `vdd-1.8-xo` (L16), `vdd-1.3-rfa` (L17), `vdd-3.3-ch0` (L23). **All four are RPM-SMD regulators** (`qcom,rpm-smd/rpm-regulator-ldoaN`);
  - SMP2P `wlan` entry from the modem (force-fatal-error, early-crash).
- **The RF and Bluetooth companion:** a **WCN3950** (`bt_wcn3990`, `compatible = "qcom,wcn3990"`; `btfmslim_codec = /soc@0/slim@340e4000/wcn3950`).
- **The modem** (`qcom,mss@24D00000`, `qcom,pil-tz-generic`, firmware `modem`):
  - RMB registers at 0x24D00000;
  - regions modem 0x80000000 (128 MiB), qbl 0x88000000, msadp 0x88200000, all no-map;
  - supplies `vdd_cx`/`vdd_mx` (RPM `smpa4`/`smpa5` levels), clocks `qt_snoc`/`qt_cnoc` through the RPM's clock controller;
  - **`qcom,tz_verify`**, the property that decides how it boots (below).
- **The transport to the modem:** SMEM at 0x88300000 (2 MiB, hwlock in the TCSR mutex at 0x24D10000); GLINK over SMEM, edge `mpss` (APCS mailbox 0x3450E2FC bit 0, SPI 117), channel `IPCRTR` for QRTR; SMP2P with the modem (SMEM items 435/428, SPI 119); the RPM over `qcom,glink-rpm` (message RAM 0x245F0000, 0x7000, SPI 153).
- **The stock modules** (vendor_boot): `icnss2.ko`, `wlan_firmware_service_v01.ko`, `qmi_helpers.ko`, `qrtr.ko`, `qrtr-smd.ko`, `qcom_glink_smem.ko`, `qcom_glink_native.ko`, `qcom_glink_rpm.ko`, `rpm-smd.ko`, `rpm-smd-regulator.ko`, `clk-smd-rpm.ko`, `smem.ko`, `smp2p.ko`, `peripheral-loader.ko`, `subsys-pil-tz.ko`, `subsystem_restart.ko`, `service-locator.ko`, `service-notifier.ko`, `isee.ko` (Microtrust's TEE driver, which holds `tz_verifier`), `gcc-bengal.ko`.
- **The host driver** is Qualcomm's `qca_cld3_wlan.ko`, in the vendor partition (`/vendor/lib/modules/5.4-gki/`), with `/vendor/etc/wifi/WCNSS_qcom_cfg.ini` and `wlan_mac.bin`.
- **The userspace services** Android runs for it (names in `super.img`): `qrtr-ns`, `pd-mapper` (the service locator), `rmt_storage` (the modem's EFS on `modemst1/modemst2/fsg`), `tftp_server` (files for the modem over QRTR), `cnss-daemon`.
- **Mainline Linux's counterpart** is `ath10k_snoc` (WCN3990) with `qcom_q6v5_mss`/`qcom_q6v5_pas`, `qrtr`, and the userspace `pd-mapper`, `rmtfs`, `tqftpserv`. It runs WCN3990 phones (SDM845, SM6115) with their stock `wlanmdsp.mbn`. That is evidence that a non-Qualcomm host can drive this firmware family, not that it works here.

## How the stock kernel boots it

The order, from `subsys-pil-tz.c` and `icnss2`:

1. **The RPM** is already running (`rpm_a`). The kernel votes the modem's `cx`/`mx` levels and bus clocks, and the WCN's four LDOs, over glink-rpm (RPM-SMD key/value requests).
2. **The modem's images** are loaded by the AP from the `modem` partition (`/vendor/firmware_mnt/image/`):
   - `msadp.mbn` into the msadp region, `qbl.mbn` into the qbl region (both with JLQ's `IM*H` header: `MSAD`/`QBL*`, load 0x88200000/0x88000000, "R510");
   - `modem.mdt` and `modem.b00`–`b29` into the 128 MiB modem region (a Qualcomm MBN: 31 program headers, the hash segment at 0x86900000, entry 0x80000000, QDSP6).
3. **The authentication and start go through the TEE.** With `qcom,tz_verify` (set in this tree), every RMB write and the image checks go through a Trusted Application of Microtrust's TEE (iSEE 3.5, "Soter", in `tos_a`):
   - `tz_verifier_init()` opens a session to the TA `4c4a23f2-3300-11ec-8a5a-17348e137fdd` (GlobalPlatform TEEC API, in `isee.ko`);
   - for msadp, qbl and the modem, the kernel hands the TA each image's signature header and its physical ranges; the TA checks them and writes the RMB registers (`RMB_DP_*`, `RMB_MBA_IMAGE`, `QTANG_BOOT_REQUEST`, `RMB_PMI_*`, `RMB_MBA_COMMAND`), and reads back `RMB_MBA_STATUS`/`QTANG_BOOT_STATUS`/`RMB_PBL_STATUS` until the modem says it authenticated (bit 5 of the status);
   - **the TA is not inside the TEE image:** `super.img` holds a file `4c4a23f2330011ec8a5a17348e137fdd.ta` (the vendor partition), so the TEE loads it through Microtrust's normal-world agent.

   The driver has two other paths: `self_auth` (the AP writes the RMB registers itself, the modem's own boot code checks the images) and an OP-TEE SMC (`optee_handle_register`). This tree selects neither. Whether the RMB registers are writable from the normal world is not known.
4. **The modem asks the AP for services** over QRTR: the service locator (the modem's protection domains, among them WLAN's), remote storage for its EFS (`modemst1`, `modemst2`, `fsg`), and TFTP for files.
5. **The WLAN firmware** `wlanmdsp.mbn` (WLAN.HL.3.4.2.c4-00100-QCAHLSWMTPLZ-1) is started by the modem in its WLAN protection domain. Its QMI service, WLFW (`wlan_firmware_service_v01`, instance 0), then appears on QRTR.
6. **`icnss2` talks to WLFW:** capabilities, the board data file `bdwlan.*` and `regdb.bin` downloaded by QMI, MSA memory info and ready (the `wlan_msa` region), the copy-engine configuration, mode ON.
7. **The host driver** runs the copy engines at 0x2C800000 (HTC, HTT for data, WMI-TLV for control): scanning, the vdev and peer, keys, frames.

## The firmware, and where it lives

In the `modem_a`/`modem_b` partition (`NON-HLOS.bin`), directory `image/`; Android mounts it read-only at `/vendor/firmware_mnt`:

| File | Size | SHA-256 | What |
|---|---|---|---|
| `msadp.mbn` | 17604 | `bd598ca9…1a427053` | the modem's first stage, `IM*H` "MSAD" |
| `qbl.mbn` | 291480 | `4bd63901…feaca3f6` | the modem's boot loader, `IM*H` "QBL*" |
| `modem.mdt`, `modem.b00`–`b29` | 12152 + ~50 MB | `.mdt` `4e012343…0f94ce57` | the modem (MPSS), QDSP6 ELF in MBN form, split |
| `wlanmdsp.mbn` | 4041588 | `6f2dd651…32cfa6f0` | the WLAN firmware the modem runs |
| `bdwlan.bin` and 11 regional variants | 26328 each | `bdwlan.bin` `f163dec7…6ab6f9c1` | the WCN's board data |
| `modem_pr/mcfg/…` | | | the modem's configurations ("kamorta", Qualcomm's Bengal-family modem) |

Elsewhere:

- the verifier TA `4c4a23f2330011ec8a5a17348e137fdd.ta`, in the vendor partition (inside `super`);
- `WCNSS_qcom_cfg.ini`, `wlan_mac.bin`, in the vendor partition (only Qualcomm's host reads them; MIND would not);
- the modem's EFS in `modemst1`, `modemst2`, `fsg` (the IMEI and RF calibration; the phone's own data; written by the modem through `rmt_storage`);
- `persist` (calibration and Wi-Fi/BT MAC addresses on many Qualcomm phones).

All of it is proprietary. AGENTS.md section 3 applies: a script fetches the files on the maintainer's machine from a named source (Xiaomi's ROM or OTA, as 100005-MOB-0027 fetched the bootloaders), checks each by SHA-256 into `proprietary/`, and copies them onto the phone's MIND volume under `data/firmware/`; nothing enters the repository or an image that leaves his machine. The EFS and `persist` are the phone's own data: they are never read from the eMMC by MIND (init never lends the eMMC host) and never copied into a script's source.

## The verdict

**Feasible in principle, very large, and gated by two unknowns that could each stop it.**

- **Nothing in the Wi-Fi path is a hardware block MIND can drive alone.** The radio is behind the modem's DSP, which is started by the TEE, which needs the vendor's TA from the vendor partition. MIND must speak, in order, RPM-SMD, the TEE's client protocol (and its TA loading), the PIL handshake, SMEM/SMP2P/GLINK/QRTR/QMI, three AP-side services for the modem, WLFW, and the WMI-TLV/HTT host protocol.
- **Gate G1, the TEE.** MIND would be the TEE's normal-world client: Microtrust iSEE 3.5 ("Soter"; its kernel side, `drivers/teei/300`, is GPL and in Xiaomi's tree: an OP-TEE-style message protocol plus Microtrust's scheduling, notify queues and the "backward" agent through which the TEE loads TAs and keeps its files). Opening the verifier TA likely needs that agent to serve the `.ta` file, and possibly the TEE's own storage (RPMB, `Soter:DEV_SET_RPMB_KEY=yes`). If the TEE refuses a client that did not boot it the way Android does, the modem cannot start this way. The `self_auth` path is the fallback, unknown until tried.
- **Gate G2, the modem without Android.** It expects its EFS through remote storage, the service locator and TFTP. MIND can serve the EFS from RAM (empty, or a copy the maintainer makes), never writing the eMMC. Whether the modem starts the WLAN domain without SIM, IMS and with an empty EFS is unknown; on mainline phones it does with `rmtfs`, `pd-mapper` and `tqftpserv` alone.
- **The size,** a rough estimate in new code (MIND's Rust, ring 3), excluding tests: RPM-SMD client 1.5k lines; TEE client with TA loading 2–4k; modem loader 1k; SMEM/SMP2P/GLINK/QRTR/QMI 4–5k; service locator, remote storage and TFTP 1.5k; WLFW 1.5k; the host driver (copy engines, HTC, HTT, WMI-TLV, scan, join, keys) 8–12k. **About 20–25k lines**, several months of agent work at the pace of the rtw89 and bcm_fmac drivers, with runs on the phone in every stage.
- **The risks besides the gates:** the TEE and the modem are closed and may misbehave after an unusual start (mitigated: every run starts from a cold or warm reset of the phone, and nothing is written outside RAM); RPM votes that collide with what the boot chain set (the RPM aggregates; a wrong vote may brown out a rail, so every vote is the stock kernel's own value); KRN's grants for SMC calls, which do not exist in MIND today.

Mainline's experience makes stages W4–W8 likely to work once the modem runs. W3 (the TEE) is the stage that decides the path.

## What MIND needs, and from whom

| Piece | What | Track |
|---|---|---|
| Grants | SMEM (2 MiB, no-map, shared), the RPM message RAM, the APCS IPC mailbox word, the TCSR mutex, the modem's regions and `wlan_msa` as DMA memory, the copy-engine window, interrupts 117, 119, 153, 160–171 and the modem's watchdog and ready lines | KRN (init's grants, 100005-KRN-0361's pattern) |
| SMC to the TEE | A kernel path for a ring-3 driver to make the TEE's SMCs (an allowlist of function IDs, the shared memory lent by the kernel), a new ABI | KRN (ABI only in KRN tasks) |
| RPM-SMD client | glink-rpm over the message RAM; the regulator and clock votes | DRV (a `rpm_smd` service) |
| TEE client | Microtrust's client protocol, the TA-loading agent, the verifier TA's commands | DRV (with MOB for the phone runs) |
| Modem loader | msadp, qbl, modem `.mdt`/`.bNN` into their regions; the RMB handshake through the TA | DRV |
| IPC | SMEM, SMP2P, GLINK over SMEM, QRTR, a QMI encoder | NET (QRTR as a transport) with DRV |
| AP services | the service locator, remote storage from RAM, TFTP from the firmware files | DRV, MOB |
| WLFW client | capabilities, BDF and regdb download, MSA, CE configuration, mode | DRV |
| Host driver | copy engines, HTC, HTT, WMI-TLV | DRV (a new `wcn_wifi` driver) |
| The station | today's `wlanhw.wit` carries raw 802.11 frames for `wlan`; WMI-TLV firmware scans, keeps peers and keys itself. A profile for an offloaded MAC is needed, as `fullmac.rs` is for `bcm_fmac` | NET |
| Firmware fetch | WLAN pair from `scripts/firmware/jr510.py` into `proprietary/`, verified before a separate post-write copy | MOB |

## The staged plan

Each stage ends with a run on the phone whose lines come back over USB (100005-MOB-0031) and a decision.

- **W1. What the boot chain leaves (started, MOB).** `mind_wcn` in our U-Boot reads SMEM (its version, partitions, items, socinfo) and the glink-rpm table at the end of the RPM's message RAM; it writes nothing. It answers: is SMEM set up before MIND, in which layout; is the RPM's glink table there; which items exist before the modem ever ran. Work:
  - [x] `tools/jr510_uboot/files/board/jlq/jr510/mind_wcn.c`; the SMEM range mapped as device memory; `mind_boot` runs it at every start;
  - [x] `smem_fixture.py` and `qemu_check.py --load`: shown in QEMU (below);
  - [x] one run on the phone, its lines in the log (below, run mob41-wcn1).
- **W1b. The modem's registers from the normal world (MOB).** A separate, explicit `mind_wcn rmb` reading `RMB_MBA_STATUS`/`RMB_PBL_STATUS` at 0x24D00000: if they read, the `self_auth` path is worth a try; a secured register may abort, so it runs once, by hand, after W1.
- **W2. The firmware fetch (MOB).** The script, the SHA-256 list (this issue's table), `proprietary/`, the copy onto the volume; THIRD_PARTY.md names the script and the source.
- **W3. Gate G1, the TEE (DRV with KRN).** KRN's SMC path; a minimal Microtrust client that opens a session to the verifier TA and reads one RMB register through `TZCMD_OP_REG`. If it cannot be opened, try `self_auth` (W1b's answer). If neither, the native path stops here, and this issue says so.
- **W4. RPM-SMD (DRV, KRN grants).** The votes the stock kernel makes for the modem and the WCN, each value from the stock tree.
- **W5. The modem runs (DRV, MOB).** The loader and the handshake; SMEM/SMP2P/GLINK/QRTR; the service locator, remote storage from RAM, TFTP. Done when the modem's services appear on QRTR and WLFW is announced.
- **W6. WLFW (DRV).** BDF and regdb, MSA, CE configuration, mode ON. Done when the firmware reports ready.
- **W7. The host driver (DRV, NET).** Copy engines, HTC, HTT, WMI-TLV; scan; join a WPA2 network through the station; DHCP.
- **W8. The goal (MOB, APP).** `improve` sends a request to the MIND Hub server from the phone, and the updater takes a release over Wi-Fi.

Requests to KRN, NET and DRV are sent when their stage is next, not before: W3's SMC path is the first, and only if W1 and W1b give no reason to stop.

## Asks for the maintainer

1. **The verifier TA and the TEE.** May MIND talk to the phone's TEE (Microtrust) as Android does, including loading the vendor's TA? It touches only RAM, but it is the phone's security firmware.
2. **The modem's EFS.** For W5, an empty EFS served from RAM is the default. A copy of the phone's own `modemst1`/`modemst2`/`fsg` (the IMEI and calibration) would need root in Android or EDL, and is private data that never leaves his machine: is that acceptable, or do we stay with an empty EFS?
3. **PMIC writes.** The WCN's LDOs and the modem's rails are the RPM's; MIND votes through the RPM and writes no PMIC register itself. If RPM voting fails, writing those LDOs over SPMI directly would go beyond the current rule («PMIC: no writes beyond what the existing code does»): it is asked then, not now.
4. **Android in between.** A run of stock Android (restoring `boot_a`) would let us list `/vendor/firmware_mnt`, `/vendor/thh` (the TA directory) and the services' logs with adb, read-only. Is a restore of the stock `boot_a` for an hour allowed when W3 needs it?

## Acceptance criteria

- [x] The Wi-Fi block, its remote processor and its boot, the transport, the host driver, the firmware files and their place, and the grants MIND needs, recorded with their sources (this issue).
- [x] W1 built: `u-boot.bin` 593368 bytes, SHA-256 `fa4058f1…5e892950` (Ubuntu 24.04's gcc-aarch64-linux-gnu 13.3.0, recorded in build.sh); in QEMU with the made-up SMEM, the screen shows version 12, the `$TOC` with both partitions and their items, socinfo id 494, and the RPM's table absent (the window reads all ones there). Evidence for QEMU only (MC-12.1).
- [x] W1 on the phone: the `WCN:` lines in U-Boot's console fetched over USB (run mob41-wcn1, below).
- [x] W3's gate (G1, the TEE) passed on the phone (`mob42-pil4`, 100005-MOB-0042): Soter boots from U-Boot with read-only RPMB, the verifier TA authenticates and starts the modem (`RMB_MBA_STATUS 0x3F`), and the modem populates SMEM GLINK/SMP2P items; the native path continues into W4–W8 (W1b normal-world RMB self-auth is no longer needed as a fallback).
- [x] W4–W6 passed live on the phone (`20261213T193047Z-mob41-w6b-calreport`, below): Gate G2 cleared — RPM-SMD votes, GLINK/SMP2P/QRTR, RAM-only RMTFS, Service Locator, TFTP `wlanmdsp.mbn`, and WLFW (`0x45`) reach **`FW_READY_IND (0x21)`** with zero modem crashes and clean return to stock fastboot. Evidence for this phone and stock firmware only (MC-12.1).

## Related

- [100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done): the phone, the stock tree's reserved ranges, U-Boot in `boot_a`.
- [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md): the run's log back over USB, which carries W1's lines.
- 100005-MOB-0040 (on its branch): the U-Boot this is built on.
- [100005-MOB-0030](100005-MOB-0030-poco-c40-pmic-service.md): `spmi_pmic`, the PMIC's one owner.
- 100005-DRV-0151 (on its branch): the DWC2 host driver, for USB devices on the OTG port.
- `bcm_fmac`, `wlan/src/fullmac.rs`: the station's path for a radio that keeps its own MAC.

## Progress (2026-12-13)

- The feasibility above.
- W1 made and shown in QEMU on `claude/100005-MOB-0041-poco-c40-wcn-probe` (on `claude/100005-MOB-0040-dwc2-host-mark`, which lands after 100005-MOB-0031).
- **W1 on the phone** (run `20261213T123258Z-mob41-wcn1`, 12:33 UTC; U-Boot `5c3221f5…d203b481`, boot image `2a108be7…`; MIND from the volume of run wm4 without its `wm.conf`, restarted after 1 min; back in the stock fastboot in 110 s, the log fetched in 49 s). The lines, from `uboot-console.txt`:
  - `SMEM at 0x88300000+0x200000: version 12 (word 000c0000), initialized 1, free 0x1000, available 0x0`;
  - `$TOC version 1, 6 partitions`: the global one (`fffe-fffe` at 0x1000+0x132000) holds items 137 (0x28), 136 (0x28) and 602 (0x150); the apps–modem (`0000-0001`, 0x7c000), apps–host 2 (`0000-0002`, 0x30000) and modem–host 2 (`0001-0002`, 0x20000) partitions are set up and **empty** (0x20 used, the header alone); two `ffff-ffff` entries cover the header page and the `$TOC` page;
  - item 137 reads `format 0x3, id 1, version 0x30205ff`: not Qualcomm's socinfo layout as Linux reads it (the phone's `soc0` says id 494 through JLQ's `socinfo.ko`), so it is recorded, not interpreted;
  - `RPM glink-rpm table, 6 entries: ap2r@0x200+0x6f8 r2ap@0x900+0x6f8 mp2r@0x1200+0x6f8 r2mp@0x1900+0x6f8 pm2r@0x2200+0x6f8 r2pm@0x2900+0x6f8`.

  **What it says:** the boot chain sets up SMEM (Qualcomm's version 12) and the RPM's glink FIFOs before U-Boot; no GLINK, SMP2P or modem item exists yet, so the modem has not run in this boot and the AP side (MIND, as Linux) would create the edge's items itself. The RPM speaks glink-rpm in Qualcomm's layout, so W4's RPM-SMD client follows Linux's `qcom_glink_rpm.c` and `rpm-smd.c`. Evidence for this phone and this boot chain only (MC-12.1).
- The first build printed the header's global table even for version 12, where it is unused (`248(0x88a5a5) 253(0x0)` on the phone, meaningless). `fa4058f1…5e892950` prints it only for older versions; nothing else changed, and it was checked in QEMU, not on the phone.
- The phone's `boot_a` now holds `2a108be7…` (this branch's first build, which holds 100005-MOB-0040's mark too).


## Progress (2026-12-13, later): W3 shown, and what W4–W8 take, from the phone

**The maintainer's order:** Wi-Fi first, then the Effector agent on the phone over that Wi-Fi; calls and SMS after. So the modem is started only as far as the WLAN firmware needs: no QMI voice, SMS or SIM work, unless the Wi-Fi start needs it.

**W3 (the TEE), 100005-MOB-0042 — DONE (2026-12-13, run `20261213T180126Z-mob42-pil4`):** from U-Boot (`b9c93d8692554f7d…`), Soter boots, read-only RPMB serves the anti-rollback check (counter 4138, block 12702), both vendor TAs load through our file service, all 29 loadable modem segments copy and zero-fill into `0x80000000+0x6900000`, `TZCMD_AUTH_BOOT` succeeds (`ret 0`, `Succeed to verify image signature`, `succeed to do anti-rollback check`), and `RMB_MBA_STATUS` reaches `0x3F` (bit 5 set) in 216 ms. Immediately after, `mind_wcn smem` shows the modem running and populating SMEM: `0000-0001` (apps–modem) holds `605(0x20)`, `478(0x20)` (GLINK descriptor), `480(0x4000)` (GLINK FIFO), `435(0x158)` (SMP2P), `611(0x1000)`; `0001-0002` holds `478(0x20)`, `479(0x4000)`, `437(0x158)`; `fffe-fffe` gained `404(0x2000)`, `79(0x9c40)`, `78(0x8)`, `417(0x8)`, `421(0x100)`. Gate G1 is cleared on this phone and stock firmware (MC-12.1). The native path continues to W4–W8.

**W4, the RPM's votes** (glink-rpm, as `qcom_glink_rpm.c` and `rpm-smd.c`; the phone's table: `ap2r@0x200+0x6f8`, `r2ap@0x900+0x6f8` in the message RAM at 0x245F0000; the APCS IPC word at 0x3450E2FC, bit 14; GIC SPI 153):
- the modem's proxy votes: `rwcx` and `rwmx` levels (PM6125 S4/S5 as levels) and the `qt_snoc` (200 MHz) and `qt_cnoc` (75 MHz) bus clocks;
- the WCN's LDOs, as the stock tree sets them: `ldoa` 8 (vdd-cx-mx, 728 mV, 640 mA load), 16 (vdd-1.8-xo, 1.8 V), 17 (vdd-1.3-rfa, 1.304 V), 23 (vdd-3.3-ch0, 3.304 V);
- the fallback the maintainer allowed: the same LDOs written over SPMI if the RPM refuses.

**W5, the transport and the modem's services:**
- SMEM v12 as the boot chain leaves it (W1); the AP creates the GLINK FIFO items in the apps–modem partition and SMP2P items 435 (out) / 428 (in);
- GLINK over SMEM to edge `mpss` (APCS bit 0, SPI 117), channel `IPCRTR` (intents 0x800×5, 0x2000×3, 0x4400×2); SMP2P (APCS bit 2, SPI 119), entries `master-kernel` and `wlan`;
- QRTR name service on the AP, then three services the modem looks for: the service locator (domains from the modem partition's `modemr.jsn` and `modemuw.jsn`: `msm/modem/root_pd` and `msm/modem/wlan_pd`, QMI instance 180); TFTP over QRTR (the WLAN domain's `elf_loader` reads `wlanmdsp.mbn`; the stock `tftp_server` serves `/vendor/firmware_mnt/image` read-only); remote storage for `modemst1`, `modemst2` and `fsg` from RAM (a copy the maintainer allowed to take with root, kept on LEG9; writes stay in RAM).

**W6, WLFW** (QMI service 0x45, instance 0, `wlan_firmware_service_v01`): indications, capabilities (board id), `bdwlan.bNN` (else `bdwlan.bin`) and `regdb.bin` if present, MSA info/ready on `wlan_msa` (0x88700000, 2 MiB), the copy-engine and shadow configuration, mode ON.

**W7, the host driver:** copy engines at 0x2C800000 with SPI 160–171, HTC, HTT, WMI-TLV (WCN3990 firmware WLAN.HL.3.4.2); a station profile for a firmware that scans and keeps peers and keys (NET).

**W8, then Effector:** `improve` reaches the MIND Hub server; then a phone volume with `data/effector` configuration and a `netpolicy` line for the Wi-Fi card, and the agent joining hesere as the boards' cards joined (800-LNK-0055, 0057).

## Progress (2026-12-13, evening): W4, W5 and part of W6 observed on the POCO C40 (`FW_READY_IND`)

Implemented W4–W6 bring-up in `tools/jr510_uboot/files/board/jlq/jr510/mind_wcn.c` (`mind_wcn rpm-vote` and `mind_wcn serve`) and verified end-to-end on the real POCO C40 (`frost`, stock MIUI V13.0.17.0.RGFRUXM firmware, U-Boot `a4bacd0b58f72fec…`, run `20261213T193047Z-mob41-w6b-calreport`; preceding milestones `20261213T191233Z-mob41-w5j-wlfw`, `20261213T192439Z-mob41-w5l-wlfw`, `20261213T192813Z-mob41-w6-fwready`; clean return to stock fastboot on every run):

- **W4 (RPM-SMD, `mind_wcn rpm-vote`):** `glink-rpm` on `0x245F0000` (`ap2r`/`r2ap` only; `mp2r`/`r2mp`/`pm2r`/`r2pm` are XPU-protected to modem and fault on AP read) opens `rpm_requests` (`lcid=1, rcid=1, feat=0x0`). All 9 votes return 20-byte OK: `rwcx` 0 (`swen=1, vlvl=256`), `rwmx` 0 (`swen=1, vlvl=256`), `clk1` 1 SNOC (`200000 KHz`), `clk1` 0 CNOC (`75000 KHz`), **`ipa\0` 0 IPA core clock (`150000 KHz`)**, `ldoa` 8 (`640000 uV`), `ldoa` 16 (`1800000 uV`), `ldoa` 17 (`1304000 uV`), `ldoa` 23 (`3000000 uV`).
- **W5 (SMEM/SMP2P/GLINK/QRTR/RMTFS/SERVLOC/TFTP):**
  - **Mandatory IPA boot dependency discovered live:** without RPM `"ipa\0"` `150000 KHz` + SMP2P AP->MPSS (item `428`) entry `"ipa" = 0x1`, the modem's `ipa_dl` task starves and hits `dog_hb` `ERR_FATAL` (read from SMEM item `611`) before RCINIT finishes. With them, `SMP2P 435` reports `slave-kernel = 0x6` (`ERR_READY | PROXY_UNVOTE`, no `ERR_FATAL`), `ipa = 0x2`, `wlan = 0x0`, and SMEM item `611` is empty.
  - **RAM-only `rmtfs` (`svc=14`, `inst=0x1`):** serves staged EFS copies from DRAM (`0xB3500000`, DMA buffer `0xB4000000`, absolute `data_phy_addr` in `RW_IOVEC`), never writing eMMC. All 35+ modem QMI services come up live (`SERVREG_NOTIF 0x42`, `SSCTL 0x2b`, `WDS 1`, `DMS 2`, `NAS 3`, `QOS 4`, `WMS 5`, `AUTH 7`, `AT 8`, `VOICE 9`, `CAT 10`, `UIM 11`, `PBM 12`, `LOC 16`, `PDC 49`, etc.).
  - **Service Locator (`0x40`) + TFTP (`4096`):** modem queries `"tms/pdr_enabled"` and `"kernel/elf_loader"` (`msm/modem/wlan_pd`), probes TFTP with `WRQ "/readwrite/server_check.txt"` (5 B), then pulls **`RRQ "/readonly/vendor/firmware_mnt/image/wlanmdsp.mbn"`** (`blksize=7680`, 527 blocks, 4,041,588 B) in < 1 s once `QRTR RESUME_TX` carries `{dst_node, dst_port}`. `SERVREG_NOTIF "msm/modem/wlan_pd"` transitions to `0x1FFFFFFF` (`UP`) and `QRTR NEW_SERVER svc=69(0x45) inst=0x1` (`WLFW`) appears.
- **W6 (WLFW QMI `0x45` live to `FW_READY_IND`):**
  - `IND_REGISTER (0x20)` with WCN3990 TLVs `0x10`/`0x13`/`0x14`/`0x15` (`client_id=0x4B4E454C`)/`0x18` -> `QMI_RESULT_SUCCESS`.
  - `MSA_INFO (0x2d)` (`0x88700000 + 0x200000`) -> `SUCCESS`, TLV `0x03` returns 2 regions: `0x88700000+0x10000` (`secure_flag=1`) and `0x88710000+0x1f0000` (`secure_flag=0`).
  - `MSA_READY_IND (0x2b)` received; `MSA_READY (0x2e)` -> `SUCCESS`.
  - `CAP (0x24)` -> `SUCCESS`: `chip_id=0x0120`, `chip_family=0x4007`, `soc_id=0x40670000`, `fw_version=0x342f0064`, build `"2022-07-30 22:01"`, `"QC_IMAGE_VERSION_STRING=WLAN.HL.3.4.2.c4-00100-QCAHLSWMTPLZ-1"`, TLV `0x11` (`board_info`) absent -> `bdwlan.bin`.
  - `BDF_DOWNLOAD (0x25)` (26,328 B `bdwlan.bin` in 5 segments of <= 6144 B, TLV `0x15` `bdf_type` = `u8(0)`) -> `SUCCESS` on all 5 segments.
  - `CAL_REPORT (0x26)` (`meta_data_len=0`) -> `SUCCESS`, followed by `PIN_CONNECT_RESULT_IND (0x2c)` (`pwr=0, phy_io=0x822b`) and **`FW_READY_IND (0x21)`**!
- **Backup completed before EFS staging:** read-only `mind_emmc_ro` dumped and SHA-256 verified `gpt`, `bkgpt`, `modemst1`, `modemst2`, `fsg`, `fsc`, `persist`, `persistbak`, and partition table to `~/.local/share/mind-bench/poco/efs-backup/20261213T181808Z/` and `/mnt/d/mind-wt/poco-efs-backup/20261213T181808Z/` (never committed).
- **Evidence scope (MC-12.1/12.2):** observed in U-Boot on this POCO C40 with stock MIUI V13.0.17.0.RGFRUXM firmware; MIND ring-3 `wcn_wifi` (`100005-MOB-0045`) and `WLAN_CFG`/`WLAN_MODE`/CE/HTC/WMI/HTT bring-up (W7–W8) remain next.

## Progress (2026-12-14) — W6 configuration probe

The USB gadget and host changes are integrated on the test branch. The opt-in `mind_wcn cfg` sends the WCN3990 copy-engine, service and shadow tables and then mission mode using the same request bytes as 100005-MOB-0045. A pending GLINK request stays queued until a suitable remote buffer and FIFO space are available. The probe checks the WLFW endpoint, transaction, message, TLV bounds and QMI result. A negative response or timeout leaves the probe incomplete.

Before the first configuration run, the last hardware result was FW_READY on 2026-12-13. See the subsequent runs below for the configuration responses.

### Configuration checks on 2026-12-14

U-Boot built with verification enabled at e80743a21. The binary SHA-256 was `d8cd0b3181c3ca3e68af8e60cbf987c27d2e3c04a4f452290f3896284baf8f48`. The Android wrapper was `7d0f2de226ca37e22070462bfff7ed28ca9bb12b45508ac51957a855f4b9b512`. The generated request sizes are 574 and 18 bytes. The C host check passed with address and undefined-behaviour sanitizers. Both host parsers accepted 10 responses and 3 indications replayed from the December 13 W6 trace. Rust then issued WLAN_CFG transaction 11 in the host model. The WCN and IPC suites passed 25 tests on b0e95a935. The earlier build at 5056ef32d with the same U-Boot hash reached EL2 and read the synthetic SMEM v12 fixture with two partitions and socinfo ID 494 in QEMU. The fixture has no working PMIC, SD host or modem.

[W3](../issues-done/100005-MOB-0042-poco-c40-tee-from-u-boot.done) is complete for U-Boot. Verify the EFI handoff before requesting a native implementation of the fallback. Verify [RAM ownership](requests-KRN.md#poco-c40-modem-ram-and-wi-fi-handoff-mob-2026-12-14) independently. No new hardware response is claimed here.

### Firmware accepts the host configuration (2026-12-15 Moscow)

- At 97a5f2a40 (fast-test merge 469110b42), run `20261214T212311Z-mob41-w6c-cfg` on the unlocked POCO C40, the checked 7d0f2de2… image in boot_a accepted both QMI responses. After CAL_REPORT, FW_READY and the 574-byte WLAN_CFG (0x23, transaction 11), the 18-byte WLAN_MODE (0x22, transaction 12) also returned success. The modem used the stock signed images and RAM-only EFS. The phone returned to stock fastboot.
- Run `20261214T213024Z-mob41-w7b-sd-ce` repeated both acknowledgements. CE0's firmware destination ring has 32 entries and CE2's firmware source ring has 64. Both firmware write indices were 1 and both read indices 0. The host halves were empty. These registers alone do not identify the queued message. The opt-in HTC diagnostic checks the peer rings and performs bounded transfers in a reserved pool.
- The 14.6 GiB microSD (4-bit, three MBR partitions) has BOOTAA64.EFI, kernel.elf and init.elf on partition 1. Neither MIND/BOOT0 nor MIND/BOOT1 exists. The installed RAM volume cannot hold a durable slot update. Verify the native MIND card driver and prepare a separate signed slot layout before testing update and rollback. The above checks did not write the card.

### First HTC exchanges on the phone (2026-12-15 Moscow)

Runs `20261214T213908Z-mob41-w7c-htc` and `20261214T214144Z-mob41-w7d-htc` at 9e5c9bbeb (fast-test 714b53283, boot_a ac5561ca…) reached HTC READY over CE2. The target announced 2 credits of 2184 bytes and 22 endpoints. CE0 requests received successful replies for WMI (0x100, endpoint 1, max 2040) and HTT (0x300, endpoint 2, max 2000). After SETUP_COMPLETE_EX both commands failed the final check. The first WMI frame has 56 bytes, event ID 3, first tag 559 with 20 bytes. This is SERVICE_AVAILABLE. The old 0x1001 expectation was wrong. Accept bounded availability reports before looking for SERVICE_READY (ID 1, tag 32). Neither event means the station has joined. Both runs returned to stock fastboot.

The C layout and parser checks with ASan and UBSan, 25 Rust WCN/IPC tests and a synthetic QEMU EL2 boot with SMEM v12 passed on 9e5c9bbeb. Only the two phone runs exercised CE hardware.

### WMI capabilities on the phone (2026-12-15 Moscow)

- The checked U-Boot image a8297045… at e039fca79 (fast-test 08be534a9) passed the C host checks with ASan/UBSan and the EL2 QEMU boot. Runs `20261214T214608Z-mob41-w7e-htc` and `20261214T214725Z-mob41-w7f-htc` then returned success on the POCO. The 56-byte availability frame was followed by a 332-byte SERVICE_READY with a 128-byte fixed structure. ABI 0x01000000 revision 1186, one RF chain, zero host memory requests, scan list limit 68. The camera facing the phone also showed the U-Boot console during the bench run.
- All five CE2 frames from the second run replayed through the actual Rust HTC and WMI parsers at 4084cc4c3, after fast-test merge 423a11677. 27 host tests passed, and both release targets built. The WMI service report leaves the radio unready and unjoined. The profile does not authorize any channel. No captured data enters the repository.
- Run `20261214T215412Z-mob41-w7g-htc` repeated this result and showed an empty CE3 host ring with one firmware destination posted. The separate wmi command adds a single zero-chunk initialization request generated with the Rust encoder. Do not assume Wi-Fi connectivity from the result.

### Station address and WMI READY on the phone (2026-12-15 Moscow)

- Runs w7h through w7k identified three intermediate reports between CE3 WMI_INIT and the 100-byte READY on CE2. Their event IDs and first TLV tags were 0x4009/428, 0x4022/820 and 0x3a001/609. Neither a report nor successful status by itself means the station is usable. The w7k and w7m checks failed even with matching ABI 0x01000000.1186 and status 0. The w7m READY contained six zero address bytes.
- In `20261214T222010Z-mob41-w7n-wmi` and `20261214T222152Z-mob41-w7o-wmi`, 796249fb7 (fast-test fba3603ee, boot image 170534d5…) ran the separate `mind_wcn station` command. The modem supplied a valid unicast WLAN address via DMS. WLFW acknowledged MAC_ADDR, WLAN_CFG and WLAN_MODE in sequence. Each WMI READY matched DMS, step 10 returned 0 and the handset returned to stock fastboot. The driver does not print the address. The bench restored the pre-test U-Boot 511ebb1c… to boot_a and rechecked slot A. The other slot, modem storage and microSD were not written.
- The Rust driver at 5deae1a24 (fast-test 29e7eb5f9) built for AArch64 and x86-64. All 34 WCN and IPC tests passed on the host. Five actual CE2 inputs replayed on the synthetic register and DMA model produced the exact four U-Boot commands (16, 16, 20 and 228 bytes). WMI READY on the MIND path is covered by synthetic inputs only. The diagnostic U-Boot also passed the ASan/UBSan checks and QEMU EL2 startup.
- The user-space driver still needs the KRN grants, a single-owner modem handoff and the RAM storage service. No scan, association, DHCP, TLS or Effector operation was exercised. The removable medium had a root-layout installation without boot slots. The diagnostic EFI provider forbids writes. A signed trial requires a boot-time attempt counter and rollback before activation, covered by the UPD request above.

### HTT 3.109 and passive reception (2026-12-15, POCO C40, U-Boot only)

- Runs w7p and w7q stopped at a post-READY notification (0x401f, tag 792) and then a credit for endpoint 1 delivered on HTC endpoint 0. A credit alone cannot complete a command. With both handled, w7r completed a one-channel survey. Run w7s explicitly confirmed the dwell frequency of 2447 MHz. Neither received a beacon.
- Run `20261215T005001Z-mob41-w7t` on 6f9c72765 reported four dwell events and channel statistics on 2412, 2437, 2447 and 2462 MHz. Run w7u at 8682f4ac7 also confirmed HTT 3.109 on CE4 and CE1. No management frames were returned in either run.
- At cbf4f98c7, boot_a image 41aa6cdc8bcb8024, the probe supplied the 64-bit RX ring before the WMI channel list, station vdev and passive survey. `20261215T010708Z-mob41-w7v` and `20261215T010832Z-mob41-w7w` returned 36 and 28 beacon frames respectively. The second run used the same bootloader without reflashing. At d04fadfcb (fast-test 26c8a9b15), boot_a image ca33e22dcd2ca0a4, `20261215T011826Z-mob41-w7x` returned 25 beacon frames in 1324 ms. All three runs reached each requested frequency and successful completion with matching IDs. These are counts of frames, with possible repeats. No network name or address is reported. WMI delivered the frames. The HTT buffer completion count stayed zero, so this does not establish data reception through HTT.
- Each run used the private local firmware bundle, volatile storage snapshot and read-only RPMB. The handset returned to stock fastboot. The probe has no association, WPA2, IP or release path. The [MIND driver](100005-MOB-0045-jr510-wlan-stack.md) still needs hardware verification. See [the updated KRN request](requests-KRN.md#poco-c40-jr510-wcn_wifi-boot-image-mmiodma-regions-and-irqs-in-init-mob-2026-12-13) at f8102de14.

### Returning EFI application on the POCO C40 (2026-12-15 UTC)

The same unlocked frost A handset and ca33e22d… boot image ran the pinned build's 16,561-byte helloworld.efi (09fd8b24…). The application reported a device tree and returned success. The bench staged it over USB in RAM, first alone (013227Z), then after the local firmware bundle. RPMB was read-only and modem storage writes went to RAM copies. No partition was flashed in this series. Each run returned to stock fastboot.

| Run suffix | RPM votes relative to modem authentication | Pause after EFI return | WMI beacons |
|---|---|---:|---:|
| 013339Z-mob41-efi-after-auth | before authentication | 0 s | 26 |
| 013520Z-mob41-efi-after-2s | before authentication | 2 s | 26 |
| 013650Z-mob41-efi-deferred-rpm | after EFI | 0 s | 28 |
| 013824Z-mob41-efi-deferred-5s | after EFI | 5 s | 28 |
| 014408Z-mob41-efi-headers | after EFI | 2 s | 28 |

All five runs authenticated the modem before EFI. On return, U-Boot received WMI READY with the DMS address and completed a passive survey on 1, 6, 8 and 11. All nine deferred RPM votes received responses. The last run also read only the AP/MPSS partition and SMP2P header words for the handoff check. The partition at SMEM+0x153000 reported size 0x7c000 and uncached cursor 0x5208. Item 435 at +0x1570a0 had 0x158 bytes with 4 bytes of padding, SMP2P v1 with SSR_ACK, remote-to-AP IDs and 16 slots. The AP subsequently allocated 428 and 479. The [Rust model](100005-MOB-0045-jr510-wlan-stack.md) at 45d446c32 uses these shapes. The target builds, 52 host tests, sanitized C checks and EL2 QEMU boot check passed after fast-test merge 730fb9bdf.

This exercise returned through EFI boot services. It did not call ExitBootServices, execute MIND, or test firmware state after the kernel takes over. For the first MIND handoff, leave RPM, GLINK, SMP2P, WLFW and CE untouched by U-Boot after modem authentication. A previous AP session needs a reset. The five-second observation is specific to this phone and firmware and sets no general time guarantee.

## Verified modem before one Live boot and isolated storage tests (2026-12-15)

`ce351fe28`, unlocked frost A with the V13.0.17.0.RGFRUXM fixture, boot image SHA-256 prefix `c70a2706`, run `20261215T022247Z-mob41-efi-mind01`. The USB command authenticated the modem (MBA 0x3f, PBL 1 after 316 ms) before booting the same RAM volume as `mob49-seed01` (bench `1ffac3d6f02a`, payload SHA-256 prefix `c86eb10e`). The kernel saw ten lendable device nodes instead of four, zero shared pages, an uncached DMA policy and a fresh seed. USB returned two closed blocks including 14,054 kernel and task bytes after the shell restart. The host check also read the six exact added ranges with MIND's FDT reader and JR510 guard.

The kernel ran after ExitBootServices. No MIND service used the radio in this run. Whether the modem answers MIND after that boundary is still open. Init logged `wlan NOT STARTED: NO DEVICE` and the agent reported six TLS connect attempts with `NoNetwork`.

Separate U-Boot diagnostics on the same handset with the same wireless firmware and board file, read-only RPMB, no association and no writes to the modem partitions. Each started from stock fastboot and returned there. `RMTFS` is the modem storage service, `MEMSHARE` the optional dynamic memory service.

| Run UTC (2026-12-15) | Boot image SHA-256 prefix | RMTFS | MEMSHARE | Observation |
|---|---|---|---|---|
| 022904Z-mob41-w7-noefs01 | fcb5887c | off | off | QRTR HELLO, no WLFW within 35 s |
| 023226Z-mob41-w7-blank01 | d54e561c | zeroed RAM | off | FW_READY, 14-byte DMS reply refused, no address |
| 023345Z-mob41-w7-snapshot01 | d54e561c | handset RAM copy | off | DMS match, WMI READY, HTT 3.109, 34 beacons |
| 023510Z-mob41-w7-mem01 | d54e561c | off | on | QRTR HELLO, no WLFW within 35 s |
| 023717Z-mob41-w7-snapshot02 | d54e561c | fs1 and fs2 only | off | DMS match, WMI READY, HTT 3.109, 28 beacons |

The last run supplied only the two 3 MiB modem volumes from this phone. Unused storage regions were zeroed in a temporary copy. Use this smaller input for the first MIND experiment. Blank storage cannot supply the required address on this fixture. Do not manufacture an address or persist modem writes. The observations cover four passive 2.4 GHz channels only (1, 6, 8 and 11).

## Per-request modem ports (2026-12-15)

Three U-Boot experiments on the same phone with the fs1/fs2 RAM input and no MEMSHARE narrowed the storage boundary.

| Local run (UTC) | Source | Result |
| --- | --- | --- |
| 025559Z-mob41-w7-snapshot03 | 54ea99402 | Single port refused the second OPEN |
| 025850Z-mob41-w7-snapshot04 | e5214b6b4 | Per-volume port refused ALLOC |
| 030142Z-mob41-w7-snapshot05 | e421fcd90 | Node zero, reply to each source port, DMS match, WMI READY, HTT 3.109, 28 beacons |

The last image (SHA-256 `da5e969d34a72dab382f195ffe75ce3d577f89786181521a5610fb23f701a9c1`) used the dedicated modem link. OPEN used ports 9 and 10, ALLOC used 12, reads used 13, 14 and 15, RAM writes used 18, 22 and 83. These are observations, never a list of allowed ports. The C probe received passive frames only. No credentials, modem data or network identifiers are in the fixture.

In a separate Live run (030634Z-mob41-efi-mind02) the same U-Boot authenticated the modem before MIND. This path carried no private storage. The 1ffac3d6f bench volume again reported ten device nodes, no shared pages, fresh boot entropy and a closed 14,054-byte kernel block after normal restart. The log still showed `wlan NOT STARTED: NO DEVICE` and `NoNetwork` from the enabled agent. This run does not establish a working MIND station, modem continuity after exit from firmware or any network update. The phone returned to stock fastboot.

## Passive reception and concurrent MIND Link (2026-12-15)

The 20261215T042540Z-mob41-w7-count01 run used 665788a5a on frost V13.0.17.0.RGFRUXM. U-Boot counted 19 beacons, 19 parsed frames and 9 distinct BSSIDs without overflowing the 32-entry table. The four-channel survey took 1330 ms. The earlier beacon counts are frame counts, not counts of distinct networks. The probe emitted neither addresses nor SSIDs.

In a separate run, 20261215T040658Z-mob41-efi-mind03, U-Boot e421fcd90 authenticated the modem and staged the 1ffac3d6f Live bench with a fresh seed. The host opened CDC-ACM at high speed, ran `mindlink hello` and fetched 219 lines via `mindlink log` while the Effector service was retrying. Automatic restart yielded 486 lines in the two retained blocks. The log reports no wlan device and six failed connection attempts (NoNetwork). Neither the radio service nor a server heartbeat is established by this run.


## First MIND user-service runs on the POCO C40 (2026-12-15)

The production driver plus the separate 100005-KRN-0383 branch reached WMI READY in Live MIND. Three timed boots reported 14, 12 and 11 distinct BSS on the passive survey. See [100005-MOB-0045](100005-MOB-0045-jr510-wlan-stack.md) for revisions and times. MIND Link remained usable over USB. The Effector agent ran and reported NoNetwork. Association, actual data transfer, DHCP and Effector registration are still pending. This test used no station credentials.

## Station checks on 2026-12-15

On the separate a46b1313a Live bench, [three passive surveys](../issues-done/100005-MOB-0050-poco-repeated-survey.done) completed without a new modem start and [the channel 8 station started and stopped](../issues-done/100005-MOB-0051-poco-station-channel.done) on a second boot. [HTT receive](../issues-done/100005-MOB-0052-poco-htt-receive.done) reported an empty queue on a third boot. The timer returned the phone to fastboot each time. Both MIND Link and the retained log of each matching volume showed `NoNetwork`. No association, DHCP lease, HTTPS registration, heartbeat or update on the handset.

## Paired station check, 2026-12-20 UTC

B105 reached a successful association on UZ channel 8. A106 confirmed
both key installations. A108 received a nonempty in-order indication,
closing [MOB-0052](../issues-done/100005-MOB-0052-poco-htt-receive.done).
These observations on the enrolled handset do not apply to ordinary
Live builds. See the [paired device record](../docs/boards/poco-c40-wifi.md) for the exact revisions,
failures and later trials. Wireless acceptance is separate from USB
activation in [MOB-0048](100005-MOB-0048-poco-effector.md).

A110 obtained a DHCP lease on card 2. The station stopped before the route test. See [A110](../docs/boards/poco-c40-wifi.md#a110-association-dhcp-and-a-stale-route-2026-12-20-utc).

### Wireless Effector response, 2026-12-20 UTC

[A114](../docs/boards/poco-c40-wifi.md#a114-first-wireless-effector-log-and-loss-under-traffic-2026-12-20-utc)
returned a fresh Effector journal over card 2 after the USB data link
went down. The cable stayed connected. The radio later stopped and
USB recovered. This checks the enrolled device on UZ channel 8 only.
