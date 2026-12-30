# 100005-MOB-0045 — The POCO C40's own Wi-Fi on MIND's side: RPM votes, SMEM/GLINK/SMP2P, QRTR, the modem's AP services, WLFW and the host driver's path (100005-MOB-0041 W4–W8)

**Type:** porting, driver · **Owner:** `MOB` (JR510 Wi-Fi, Antigravity and Codex) · **Priority:** P1 · **Status:** in progress (2026-12-29, A148 cable removal and B149 wireless install observed) · **Blocked by:** KRN integration review, [NET review](requests-NET.md#poco-c40-wcn3990-station-boundary-mob-2026-12-14) and physical cable reconnection · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

The maintainer wants Wi-Fi on the POCO C40's own chip first (100005-MOB-0041, on branch `claude/100005-MOB-0041-poco-c40-wcn-probe` and the TEE branch `claude/100005-MOB-0042-poco-c40-tee`). The radio is Qualcomm's integrated WCN (WCN3990 family, "ADRASTEA") whose firmware `wlanmdsp.mbn` runs inside the modem. Stages W1–W3 of 100005-MOB-0041 (what the boot chain leaves in SMEM, the firmware's place, the TEE that starts the modem) are being done on the phone by the TEE session. This issue writes MIND's side of W4–W8 ahead, so that once the modem runs the phone needs runs, not months of new code:

- **W4:** the RPM's votes over glink-rpm (the modem's `cx`/`mx` levels and bus clocks, the WCN's four LDOs);
- **W5:** SMEM items, GLINK over SMEM to the modem (`mpss`), SMP2P, QRTR and its name service, and the three AP services the modem asks for: the service locator, TFTP for `wlanmdsp.mbn`, and (optionally) remote storage;
- **W6:** the WLFW QMI client (`wlan_firmware_service_v01`): indications, MSA, capabilities, the board data, the copy-engine configuration, mode ON;
- **W7:** the host driver (copy engines at 0x2C800000, HTC, HTT, WMI-TLV) towards MIND's `wlan`;
- **W8:** wiring and grants, so that the service runs on the phone and nowhere else.

Nothing here is a guarantee of MIND (MC-12.3); host tests model the remote side from the same public descriptions the code is written from, so they show that the code does what we believe the protocols are, not that the phone's RPM or modem agree (MC-12.1, MC-12.2).

## Sources, and the licence rule

MIND is MIT OR Apache-2.0 (CONTRIBUTING.md). No GPL code is copied into the tree: the GPL sources are read for **layouts, constants and order** only, and the code is written new. Values taken from permissively licensed sources are recorded in THIRD_PARTY.md where a table of them is transcribed.

- **The phone's own tree:** the stock `vendor_boot` DTB of MIUI V13.0.17.0.RGFRUXM (dumped on LEG9 with a small FDT reader, not committed), and Xiaomi's GPL tree for frost (`MiCode/Xiaomi_Kernel_OpenSource`, branch `frost-r-oss`): `arch/arm64/boot/dts/jlq/jlq_jr510.dts`.
- **GPL-2.0, read only:** `drivers/rpmsg/qcom_glink_native.c`, `qcom_glink_rpm.c`, `qcom_glink_smem.c`, `rpm-smd.c`; `drivers/soc/qcom/smem.c`, `smp2p.c`, `qmi_encdec.c`, `service-locator.c`, `subsys-pil-tz.c`, `icnss2/{main,qmi,power}.c`; `drivers/soc/jlq/pmic/regulator/rpm-smd-regulator.c`, `drivers/soc/jlq/clk/jvcc/clk-smd-rpm.c`; `drivers/mailbox/qcom-apcs-ipc-mailbox.c`; `net/qrtr/{qrtr,ns}.c`.
- **BSD-3-Clause (Linaro), read:** `linux-msm/qrtr` (libqrtr's QMI encoder), `linux-msm/pd-mapper` (the service locator's messages), `linux-msm/tqftpserv` (TFTP over QRTR and its options), `linux-msm/rmtfs`.
- **ISC:** `drivers/net/wireless/ath/ath10k/qmi_wlfw_v01.{c,h}` (WLFW's message and TLV numbers), and for W7 `ath10k/snoc.c`, `ce.c`, `htc.c`, `wmi-tlv.c`.
- **The firmware's own files**, read on LEG9 from `NON-HLOS.bin` (FAT16, never committed): `image/modemr.jsn` and `image/modemuw.jsn` name the protection domains the service locator answers with.

## Design

### What the phone gives (from the stock tree, checked against the GPL tree)

| What | Where | Interrupt in | Doorbell out |
|---|---|---|---|
| RPM message RAM (`qcom,rpm-msg-ram`) | 0x245F0000, 0x7000; the glink table in its last 256 bytes (W1 on the phone: `ap2r@0x200+0x6f8`, `r2ap@0x900+0x6f8`) | SPI 153, edge | APCS IPC bit 14 |
| SMEM (`qcom,smem`) | 0x88300000, 2 MiB, no-map; hwlock: TCSR mutex 3 at 0x24D10000 + 3×4 | — | — |
| GLINK edge `mpss` (`qcom,remote-pid = 1`, `transport = "smem"`) | SMEM items 478 (descriptor, 32 bytes), 479 (AP→modem FIFO, 16 KiB), 480 (modem→AP FIFO) in the apps–modem partition | SPI 117, edge | APCS IPC bit 0 |
| SMP2P with the modem (`qcom,smem = <435>, <428>`, local pid 0, remote pid 1) | SMEM items 435 (in, modem→AP, verified in `pil4.out` as `435(0x158)`), 428 (out, AP→modem); entries `master-kernel` and `ipa` out, `slave-kernel`, `ipa` and `wlan` in | SPI 119, edge | APCS IPC bit 2 |
| APCS IPC register (`jlq,jr510-apcs-global`, offset 0) | 0x3450E2FC: write `1 << bit` | | |
| WCN copy engines (`qcom,icnss`) | 0x2C800000, 8 MiB; MSA `wlan_msa` 0x88700000, 2 MiB | SPI 160–171, level | |

### W4: the RPM

- **Transport:** glink-rpm. The table at the RAM's end: magic `0x67727430` ("0trg"), a count, `{id, offset, size}` entries; `ap2r` (0x61703272) is the AP's TX FIFO and `r2ap` (0x72326170) its RX FIFO. Each FIFO is a tail word, a head word and `size` bytes of data after them; all accesses are 32-bit words, a message is padded to 8 bytes.
- **GLINK on it** is intentless (no intents asked or given). The RPM's channel is `rpm_requests`.
- **The message format is version 0**: the stock tree's `qcom,rpm-smd` node has no `reg`, so `rpm-smd.c` reads no "rev1" word and stays on v0. A request is `"req\0"`, its length, then `msg_id`, `set` (0 active, 1 sleep), resource type, resource id, data length, then key/length/value triples. The answer is `"req\0"`, a length, then `"msg#"`/4/`msg_id`, and an `"err\0"` record when refused.
- **The stock settings** are listed below. The first JR510 driver boot uses the nine observed active requests only. No sleep request is part of this bring-up.

| Resource | Keys and values | Why (stock source) |
|---|---|---|
| `rwcx` 0, `rwmx` 0, both sets | `swen` 1, `vlvl` 256 (NOM) | `subsys-pil-tz.c`, `pil_make_vote_for_qtang_cxmx` (`vdd_cx`/`vdd_mx` on S4/S5 level regulators) |
| `clk1` 1 (SNOC), both sets | `KHz` 200000 | `qcom,qt_snoc-freq`; JLQ's `clk-smd-rpm.c`: bengal SNOC is bus clock 1 |
| `clk1` 0 (CNOC), both sets | `KHz` 75000 | `qcom,qt_cnoc-freq`; bengal CNOC is bus clock 0 |
| `ipa` 0 | `KHz` 150000 | Active before enabling the four LDOs, as on the handset |
| `ldoa` 8 (vdd-cx-mx), both sets | `swen` 1, `uv` 640000 | `qcom,vdd-cx-mx-config = <640000 640000>` |
| `ldoa` 16 (vdd-1.8-xo) | `swen` 1, `uv` 1800000 | icnss2's ADRASTEA default (no config in the tree) |
| `ldoa` 17 (vdd-1.3-rfa) | `swen` 1, `uv` 1304000 | the same |
| `ldoa` 23 (vdd-3.3-ch0) | `swen` 1, `uv` 3000000 | `qcom,vdd-3.3-ch0-config = <3000000 3312000>`, the regulator framework votes the minimum |

  (100005-MOB-0041 wrote 728 mV for L8: that is the regulator's `qcom,init-voltage`; icnss2 votes the config's 640 mV.)

### W5: SMEM, GLINK, SMP2P

- **SMEM v12** as the boot chain leaves it (W1): the partition table `$TOC` in the last 4 KiB, partitions `$PRT` with host pairs. Items are allocated in the apps–modem partition's uncached area: a 16-byte header (canary 0xA5A5, item, padded size, data padding, header padding), sizes padded to 8, `offset_free_uncached` moved last; an item that exists is taken as it is (the modem or U-Boot may have made it). Every change holds the TCSR mutex 3 (write our id 1, read it back; write 0 to release).
- **GLINK native:** commands of 8 bytes (`cmd`, `param1`, `param2`), padded to 8: VERSION/ACK (version 1, features: intent reuse), OPEN/OPEN_ACK with the name, INTENT, RX_DONE (with reuse), RX_INTENT_REQ/ACK, TX_DATA/TX_DATA_CONT with chunk and remaining sizes, CLOSE/CLOSE_ACK, READ_NOTIF, SIGNALS. The AP offers `IPCRTR` the stock intents (0x800×5, 0x2000×3, 0x4400×2) and asks the modem for an intent when it has none to send into.
- **The SMEM transport's FIFOs:** the descriptor's four words are TX tail, TX head, RX tail, RX head; TX keeps 16 bytes free (a full FIFO is never written to the brim, and a READ_NOTIF must still fit).
- **SMP2P:** the outbound item `$SMP` (0x504D5324), version 1 written last, features SSR-ACK, 16 entries of a 16-byte name and a value; `master-kernel` holds the force-stop bit. Inbound entries are read by name; a change of `wlan`'s bit 0 (force fatal error) or bit 1 (early crash) is reported. Each update rings APCS bit 2.

### W5: QRTR and the AP's services

- **QRTR over `IPCRTR`:** header version 1 (version, type, source node and port, confirm-RX, size, destination node and port: eight words), the payload padded to 4. The AP is node 1, the modem's node is learnt from its HELLO (0 on Qualcomm's phones). Control packets go to port 0xFFFFFFFE: HELLO, BYE, NEW_SERVER, DEL_SERVER, DEL_CLIENT, RESUME_TX, NEW_LOOKUP, DEL_LOOKUP. A packet with confirm-RX set is answered with RESUME_TX once taken.
- **The name service** is ours (MIND is the AP): our servers are announced to the modem on its HELLO; the modem's NEW_SERVER records are kept, so that a client finds WLFW (service 0x45). A server's instance word is `instance << 8 | version`, as libqrtr publishes it.
- **QMI:** header type (0 request, 2 response, 4 indication), transaction, message id, length; TLVs of type, 16-bit length, value. Nested strings carry a 1-byte length when their maximum is at most 256, a 2-byte one above (libqrtr's rule); variable arrays a 1- or 2-byte count as the message's definition says.
- **The service locator** (service 0x40, version 0x101, instance 0, as pd-mapper publishes it): GET_DOMAIN_LIST (0x21) answers from the phone's `modemr.jsn` and `modemuw.jsn`: `tms/servreg` in `msm/modem/root_pd` and `msm/modem/wlan_pd`; `tms/pdr_enabled` and `gps/gps_service` in `root_pd`; `kernel/elf_loader` and `wlan/fw` in `wlan_pd`; instance 180 for each. PFR (0x24) is answered with success.
- **TFTP over QRTR** (service 4096) serves only the verified `wlanmdsp.mbn` from `/readonly/firmware/image/` or `/readonly/vendor/firmware_mnt/image/`. The JR510 profile negotiates one block per acknowledgement. Its `/readwrite/` liveness probe discards incoming bytes. Error 9 ends a transfer.
- **Remote storage** (`rmtfs`, service 14). The modem used two clients with one shared 3 MiB window in both WMI READY runs. `qcom_ipc/src/rmtfs.rs` implements OPEN, ALLOC, vector IO and CLOSE for the two observed names. A private 6 MiB scratch copy receives writes. The host model validates all ranges before copying and clears the scratch copy on drop. The shared window must have separate ownership, appropriate barriers and reset-time clearing by its provider. There is no disk backend. Tests use generated bytes. The live router must not publish this service until KRN provides the guarded window and sealed snapshot specified in [the handoff request](requests-KRN.md#poco-c40-modem-ram-and-wi-fi-handoff-mob-2026-12-14).

### W6: WLFW (service 0x45, version 1, instance 0)

The order of icnss2 for ADRASTEA: IND_REGISTER (0x20: fw-ready, MSA-ready, pin-connect, client id) → MSA_INFO (0x2D: `wlan_msa` 0x88700000, 2 MiB; the answer's regions are checked to lie inside it) → MSA_READY (0x2E) → CAP (0x24: chip, board id, SoC, firmware version and build) → BDF_DOWNLOAD (0x25, segments of at most 6144 bytes: `bdwlan.bNN` for the board id, else `bdwlan.bin`) → CAL_REPORT (0x26, empty calibration ID list) → wait for FW_READY (indication 0x21) → WLAN_CFG (0x23: host version, the copy-engine pipes, the service map, shadow registers) → WLAN_MODE (0x22: mission 0). Every answer's result TLV (0x02) is checked; a failure stops the sequence with its QMI error.

### W7: the host driver (later steps of this issue)

The copy engines (WCN3990's register layout, ath10k `ce.c`), HTC (endpoint connection, credits), HTT (data), WMI-TLV (scan, vdev, peer, keys). WMI-TLV firmware scans and keeps peers and keys, but leaves authentication, association and the 4-way handshake frames to the host: MIND's `wlanfm.wit` radio is served with the handshake made by the driver with `wpa`'s code, or a new profile is asked of NET. Asked of NET when W6 has run on the phone.

### W8: wiring

- A new ring-3 service `wcn_wifi`, started by init on the POCO C40 only, bound to the exact tuple of its nodes (100005-KRN-0361's pattern). Init must bind each grant to the exact node. Before driving hardware, the service checks the platform table for the exact ranges, the capability kinds and lengths through `cap_info`, and the physical address of a DMA-backed MSA.
- **KRN request** (message to `KRN/`): the regions above lent to `wcn_wifi`, the interrupts SPI 117, 119, 153 bound, SLOT_VFS for `data/firmware/qcom/jr510/`; later the copy-engine window and SPI 160–171. The issue is Blocked by that request until it is numbered.

## Plan

1. [x] The design (this issue), the task number announced.
2. [x] `qcom_ipc/src/{shm,glink,glink_rpm,rpm}.rs`: shared memory and FIFOs, GLINK native, glink-rpm and RPM-SMD with the votes; host tests against a model RPM (`tests/qcom_glink_host.rs`).
3. [x] `qcom_ipc/src/{smem,glink_smem,smp2p}.rs`: SMEM v12 items and TCSR hwlock (matching `pil4.out` `0000-0001` items `478(0x20)`, `480(0x4000)`, `435(0x158)`), GLINK over SMEM, SMP2P (`in=435`, `out=428`); host tests against a model modem in a made-up SMEM (`tests/qcom_smem_host.rs`).
4. [x] `qcom_ipc/src/{qrtr,qmi,servloc,tftp}.rs`: QRTR v1 with AP Name Service, QMI TLV codec (reusable no_std zero-dep library shared with telephony `100005-MOB-0047`), Service Locator (`0x40`, JR510 `modemr.jsn`/`modemuw.jsn` table), read-only TFTP over QRTR (`4096`); host tests (`tests/qcom_qrtr_host.rs`, `tests/qcom_services_host.rs`).
5. [x] `wcn_wifi/src/wlfw.rs`: the WLFW QMI client (`0x45`: IND_REGISTER → MSA_INFO bounds-checked against `wlan_msa` → MSA_READY → CAP → 6144 B segmented BDF_DOWNLOAD → FW_READY → WLAN_CFG → WLAN_MODE); host tests against a model WLFW server (`tests/wcn_wlfw_host.rs`).
6. [x] `wcn_wifi/src/{jr510,main}.rs`: the ring-3 service, its strict JR510 region/compatible guards, its W4–W6 bringup loop and log lines; builds cleanly for both `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`; KRN grant request recorded in `issues/requests-KRN.md` and sent to `KRN/`.
7. [x] W7 host layers (`wcn_wifi/src/{ce,htc,wmi_htt}.rs`): WCN3990 Copy Engine 64-bit rings, HTC endpoint connection and credit accounting, WMI-TLV/HTT codecs and `WcnRadio` (`wlanfm` semantics); host tests (`tests/wcn_ce_htc_host.rs`, `tests/wcn_wifi_host.rs`). NET's question on 4-way handshake wiring follows once W6 runs on the phone.
8. [x] W4–W7 on the POCO C40 via 100005-KRN-0383 on its review branch. Logs over MIND Link. Landing is separate.

## Progress (2026-12-13, host only)

- **Nothing in this task has run on the POCO C40 phone yet (MC-12.1, MC-12.2).** All verification below is from host unit/integration tests against protocol models and bare-metal compilation on the host.
- **Shared crate `qcom_ipc/`** (pure `#![no_std]`, zero-allocation, zero dependencies, shared with telephony `100005-MOB-0047`): `shm`, `smem` (SMEM v12 matching `pil4.out` + TCSR mutex), `glink` (native intentless + intent-reuse + chunked TX/RX, `MAX_INTENTS = 64`), `glink_rpm` (AP-only TOC/`ap2r`/`r2ap` pages per JR510 XPU rule), `rpm` (v0 incl. `ipa` 150 MHz), `glink_smem` (478/479/480), `smp2p` (confirmed `in=435`, `out=428` with `"master-kernel"` and `"ipa"=0x1`), `qrtr` (v1 + Name Service + `confirm_rx` → `RESUME_TX`), `qmi` (TLV writer/reader + composite TLVs), `servloc` (`0x40` with JR510 `modemr.jsn`/`modemuw.jsn` records), `tftp` (`4096`, read-only `/readonly/vendor/firmware_mnt/image/*` & `/readonly/firmware/image/*`, plus RAM-only discard `WRQ` sink for `/readwrite/<name>` such as the modem's `server_check.txt` liveness probe).
- **Ring-3 service `wcn_wifi/`**: `jr510` (exact JR510 physical region & compatible guard + stock RPM votes), `wlfw` (W6 QMI client), `ce` (WCN3990 64-bit CE rings), `htc` (endpoint connect + credit accounting), `wmi_htt` (WMI-TLV scan/beacon parser + HTT Ethernet TX/RX + `WcnRadio`), `main` (refuses non-JR510 grants before touching any register).
- **Evidence (host only):**
  - `tests/qcom_glink_host.rs` (4 passed), `tests/qcom_smem_host.rs` (3 passed), `tests/qcom_qrtr_host.rs` (2 passed), `tests/qcom_services_host.rs` (2 passed), `tests/wcn_wlfw_host.rs` (2 passed), `tests/wcn_ce_htc_host.rs` (2 passed), `tests/wcn_wifi_host.rs` (2 passed) — 17 host tests total, zero warnings, all auto-discovered by `scripts/host_tests.sh`.
  - `cargo build --release --target aarch64-unknown-none-softfloat` and `cargo build --release --target x86_64-unknown-none` succeed for `wcn_wifi` (215 KiB / 205 KiB static PIE ELFs) and `qcom_ipc`.
  - KRN request for `wcn_wifi`'s boot image and JR510 region/IRQ grants recorded in `issues/requests-KRN.md` and sent to `KRN/`.

## Follow-up on 2026-12-14

The separate U-Boot run `mob41-w6b-calreport` reached firmware ready on the phone. The Rust client had skipped CAL_REPORT and treated asynchronous indications as permission to send another request. The client now sends the empty report after the fifth BDF acknowledgement, handles MSA ready (0x2b) and pin result (0x2c), and waits for both success and FW_READY. Each next request needs the previous transaction to finish. The service retains the pending packet when GLINK needs a remote buffer. Only the selected WLFW endpoint can answer it.

The WCN3990 model supplies the target CE settings, service routes and shadow write indices to WLAN_CFG. HTC distinguishes READY from suspend, parses eight-byte connect responses and validates a credit trailer before applying it. The Linux protocol reference is in [THIRD_PARTY](../THIRD_PARTY.md). Test with the seven `tests/qcom_*_host.rs` and `tests/wcn_*_host.rs` suites. The phone still needs a verified handoff, grants, mapped DMA rings and IRQs, HTC startup, WMI/HTT station traffic, WPA2 and DHCP. A successful QMI mode reply alone cannot establish connectivity.

## JR510 firmware transfer (2026-12-14, host)

The phone requested a ten-block window. The working U-Boot trace negotiated one block per ACK. MIND now uses that limit on JR510, retains service replies until GLINK accepts them and advertises TFTP at the three instance words seen in that run. The general TFTP server still supports multiple blocks. A repeated ACK can repeat a block, a future ACK cannot skip one, and a failed read no longer sends an empty final block. WLFW accepts exactly one four-byte result and checks the QMI frame length.

The size and block boundaries in the host regression come from the phone's transfer. The test bytes are synthetic. The original ten captured replies and three indications were also replayed locally through the Rust client and the U-Boot parser through FW_READY. The next request was WLAN_CFG, transaction 11. No device-specific data is part of the fixtures. The RAM storage and memory services and the live firmware handoff remain separate integration work.

## WMI event boundaries (2026-12-15, host)

The phone run `20261214T214725Z-mob41-w7f-htc` used the separate U-Boot diagnostic at e039fca79. WMI first sent SERVICE_AVAILABLE (ID 3, 48 bytes after HTC), then SERVICE_READY (ID 1, 324 bytes). The old model used group 1 for the base events, skipped the ABI in READY, misread the management header and used the wrong scan completion flag. The host fixtures now exercise the observed lengths and field offsets with synthetic data. No captured payload or firmware enters the tree.

Treat the reported memory request count as a requirement, with no allocation in the parser. Test the WMI_READY status and address separately. The passive scan encoder models one vdev and a channel list supplied by the station. It is not wired to hardware. Native DMA ownership, WMI_INIT, HTT transport, authenticated join, DHCP and the Effector update trial are outstanding.

## WLAN identity after FW_READY (2026-12-15, host)

On this C40 the separate U-Boot probe received WMI READY with successful status but an all-zero station address. Runs `20261214T222010Z-mob41-w7n-wmi` and `20261214T222152Z-mob41-w7o-wmi` at 796249fb7 resolved that by issuing DMS Get MAC Address for WLAN only, then waiting for WLFW MAC_ADDR acknowledgement before WLAN_CFG. Each READY matched the DMS address. No device identifiers or packet captures are part of these tests.

The MIND service now uses a separate QRTR client port for modem DMS, pins its endpoint, and limits the address exchange to ten seconds. The WLFW client exposes the address only in mission mode. The WMI parser requires an exact match with the expected station address. The CE startup path binds this address before it consumes READY. Neither reaching mission mode nor receiving READY demonstrates station authentication, link or Effector access.

## Copy Engine startup (2026-12-15, hardware acceptance pending)

After mission mode the service can use an exact ICNSS grant and a dedicated 64 KiB DMA grant in slot 5. The nonblocking exchange publishes one descriptor at a time on CE0, CE2 and CE3, checks the firmware rings and indices, and limits each completion to one second. DMA addresses come from the grant. The device must be reset before reusing the pool after a timeout. See the KRN request for that ownership contract. With only the control pool this path ends at WMI READY. It requires the outstanding boot and RAM handoff and storage service, then a separate station data path and NET integration. The earlier software ring model alone could not make descriptors visible to the device.

## Scan lifetime and modem routing (2026-12-15, host)

At e146f5eef the WCN host model caps the firmware scan and the local wait at 10 seconds, finishes once on a missing completion even across timer wrap, and ignores a late completion for a previous scan. It checks the receive channel against the requested set, refuses ambiguous elements, preserves a measured signal over an unknown one and keeps the complete receive frame if the caller has too little space. The firmware scan is still not issued by the phone service. A matching station endpoint, transport after READY, key installation and association remain pending.

At 5e240ba02 the service routes QRTR through one router with optional RMTFS. A validated private RAM store enables the modem endpoint (service 14, instance word 1, port 14). A request is served only after HELLO from node 0 and with a free reply slot. Host tests with synthetic volumes covered absence, a wrong peer, trailing bytes, FIFO pressure, read after write and an unchanged source snapshot. At that revision the entry passed no storage. The grant-gated path at b782f4bee is described below. The phone's flash was not touched. All 41 tests from the seven WCN and QCOM host suites passed. The driver built for both bare-metal targets.

## Opt-in passive transport (2026-12-15, host)

The explicit `passive24` argument after the board compatible value asks for a single four-channel diagnostic, after WMI READY and the DMS address match. This is a test path. It requires the 324 KiB private grant in the [KRN request](requests-KRN.md#poco-c40-jr510-wcn_wifi-boot-image-mmiodma-regions-and-irqs-in-init-mob-2026-12-13). A separate modem handoff and ownership agreement remain necessary. Normal operation leaves the channel set to the station.

At d04fadfcb the release targets built on x86-64 and AArch64. All 48 tests across the seven qcom and wcn host suites passed. The model checks CE1 and CE4, version 3.109, the 127 distinct HTT buffers, grants on EP0, matching dwell and completion, 168 synthetic beacon frames across multiple CE2 wraps, and a stop after 256 total receives. A short grant, wrong version, wrong credits, early completion, missing dwell and timeouts fail. Hardware wrap itself was not established. The JR510 U-Boot probe also passed the host C checks with sanitizers and EL2 QEMU. See [100005-MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md) for the separate bootloader results.

The diagnostic has its own CE progress and total deadlines. On a transport error it drops partial BSS results and invalidates READY until reset. It no longer runs the independent ten-second station scan timer, which could otherwise announce a completed scan after a CE fault. Ordinary station scans keep their specified ten-second completion. The failure regression injects an early completion, a long scheduling gap and ring exhaustion.

Do not attach the model Ethernet framing to the station. Hardware data needs HTT indications and actual buffer ownership, association and key installation. Later phone runs are recorded below. [Local peer mapping](../issues-done/100005-MOB-0058-poco-peer.done) confirmed firmware control events on the separate KRN-0383 bench. Data reception and association remain open.

### Fresh modem transport after the verifier (2026-12-15)

On the JR510 the driver now waits up to two seconds for the modem-owned descriptor, inbound FIFO and SMP2P item in the AP/modem partition. It checks the item lengths and published header under TCSR lock 3. It refuses a previous AP owner, active indices or insufficient space before allocating outbound items 428 and 479. Both AP signals including IPA ready are present at the first notification. A fatal signal on the modem or WLAN stops polling before the next copy-engine step. This relies on KRN enforcing a single owner and retaining any DMA grant through reset. It cannot take over a running bootloader session.

The host model uses the offsets and header values from the separate EFI return experiment in [MOB-0041](100005-MOB-0041-poco-c40-own-wifi.md). The Rust service still needs verification on hardware.

### Capability metadata correction (2026-12-15)

The kernel deliberately returns a zero base for MMIO and DMA through CAP_INFO. The original host fixture gave the driver the actual base, masking a refusal on every real launch. Keep the exact-address tests and add a separate fixture with the kernel ABI shapes. Require a read-only PLATFORM_NODES object in slot 36 and compare the expected nodes against its records before mapping MMIO. Refuse a missing or truncated table, overlapping pages, invalid rights and oversized grants. The station cannot determine the provenance of two equal-size MMIO capabilities from the table alone. Binding them to the right slots is init's responsibility. No ABI change is needed. The firmware, init binding and driver launch on the phone are still outstanding.

### Private modem storage (2026-12-15)

Only a complete pair of driver-local grants enables the JR510 storage responder. The driver requires slot 37 to be read-only memory containing exactly two 3 MiB images in fs1, fs2 order. Slot 38 is a separate, page-aligned 3 MiB DMA window below 4 GiB. The driver checks the two shapes, checks the reported DMA address against the JR510 carveouts, device table and CE pool, and leaves one page on each side. Kernel checks of provenance, actual guards, isolation from OS memory and reset lifetime are still required. The archived U-Boot address is not a permanent grant.

The survey refuses missing storage before any device I/O. For a grant-only diagnostic both slots may be absent, in which case no storage endpoint is advertised. A partial pair is always refused. On a valid pair the service makes a disposable private copy, drops its source mapping, and handles RMTFS in the same QRTR loop as WLAN. The transfer uses volatile aligned words and the device barriers on each side of a sector span. Service memory is cleared on normal drop. On a fault the kernel still has to quarantine the DMA allocation through modem reset and clear it before reuse. There is no eMMC write path. The actual grants remain pending [KRN](requests-KRN.md#poco-c40-modem-ram-and-wi-fi-handoff-mob-2026-12-14).

### Modem RPC lifetime (2026-12-15)

On this JR510 MPSS edge the QRTR source port is the reply address for one request. The nine requests on the phone used nine different ports. A fixed port rejects the second OPEN. A port per volume rejects the ALLOC that follows. The dedicated JR510 constructor authorizes the MPSS node on its own GLINK link. The default storage client still binds to one port. Both modes require valid non-control ports, known paths, open caller IDs, an allocated window for I/O and validated sectors. A BYE or EXIT ends the storage session. The driver must restart from fresh grants.

The host regression reproduces the handset's port, operation and sector sequence with synthetic bytes. It checks reply routing, separate volatile writes, unchanged input, malformed senders, duplicate OPEN and loss of the modem session. See [the hardware experiments](100005-MOB-0041-poco-c40-own-wifi.md#per-request-modem-ports-2026-12-15). Only the U-Boot responder has been exercised on this phone.

### WLFW and TFTP firmware inputs (2026-12-15)

The driver loads the [pinned pair](../tools/jr510_uboot/README.md#poco-c40-wlan-firmware-100005-mob-0045) once from the scoped VFS before W4. The private cache adds 4,067,916 bytes (994 pages) to the working set when a firmware endpoint is present. TFTP serves only the DSP file out of that immutable view. The board file goes through WLFW only for the observed chip, family, board selector, SoC and firmware version. Failures name the file and stage without printing payloads. The host tests cover short reads, corrupt inputs, file routing and ambiguous CAP fields. No firmware or private modem storage travels in the Live ISO. KRN still has to arrange the phone's read-only firmware endpoint.

### JR510 GLINK bootstrap and liveness (2026-12-15)

The phone's 030142Z-mob41-w7-snapshot05 U-Boot trace has eleven MPSS OPENs. The unfiltered Rust service had eight slots, acknowledged unrelated channels and did not open the AP side of `glink_ssr`. Match the probe's two-channel ownership. The local side opens `IPCRTR`, reciprocates `glink_ssr` and consumes other proposals without binding them. No voice or cellular data service is started. The generic GLINK client remains available to other callers.

The host model exercises that OPEN order with different local and remote IDs, duplicate ACKs, tied receive buffers, backpressure and fragment continuity. MIND's service reports a closed channel or a failed grant of receive buffers. After MPSS startup it waits up to 35 s for discovery, 10 s per subsequent WLFW phase, 10 s for the combined address exchange and 60 s total. Unrelated packets cannot restart these timers. Mission mode ends the boot deadline. Any error still requires reset and a new handoff. This is host coverage pending the KRN grant.

### Active power requests and a separate W7 bench (2026-12-15)

The former host-side list included five sleep requests and applied the IPA clock last. The driver now follows the nine active requests and their order observed in the working U-Boot diagnostic. It verifies the exact two freshly reset application FIFO ranges before access. A refused, malformed or missing acknowledgement stops the sequence. This changes no voltage from the on-device diagnostic and does not implement sleep.

The earlier isolated bench af88057c9 ran MIND's unmodified Rust CE, HTC, HTT and WMI startup via a U-Boot adapter after C handled W4–W6. USB runs 044213Z and 044337Z reached HTT 3.109, returned 12 and 11 distinct BSSIDs, and reported no driver error. The second run reused boot_a. The adapter, private staging and bootloader cache management are specific to the bench. No init grants, radio service, WPA2, IP or server operation were exercised.

### Whole GLINK messages on a polling edge (2026-12-15)

The POCO C40 reproduced an MPSS fatal twice with the 74060d8a2 pre-EFI Rust adapter. With per-request output, 8ab0400e8 reached WMI READY twice and saw 12 and 11 distinct BSSIDs. With failure-only counters, 10d4acb43 saw 13 once and failed on another run. The latter reported slave-kernel 7 after 884 ms, 84 requests and 82 replies, during the DSP transfer. No phone identity or radio addresses are required for that observation.

The old GLINK sender published the FIFO head separately for the header, payload and final partial word. A polling peer could read an incomplete command. Publish one head per padded fragment and order shared memory before the head and doorbell. A host peer snapshots the ring on every head write, including wrap, zero, padding and fragmentation. The hardware failure's cause and repeatability still require separate checks.

### POCO measurements after whole-fragment publication (2026-12-15)

On 2925b4534 the host peer observed one publication per fragment. The old sender failed the regression. The separate pre-EFI adapter 1beb538d5 ran the Rust W4–W7 protocol paths on the handset with its own MMIO, cache, timing and private input handling. Five completed runs reached HTT 3.109 and returned 14, 13 and 10 distinct BSSIDs, then 11 with a five-second delay before W5 and 15 with a five-second delay before W4. This sample does not establish the cause of the earlier fatal or long-term stability.

Only the driver belongs in the production branch. The adapter, its firmware inputs and the measurements above do not establish service startup in MIND, association, IP connectivity or an Effector session. These remain separate checks.

### First runs in the MIND service on the phone (2026-12-15)

The delegated KRN-0383 branch used the same handheld unit and a separately staged, read-only input. The first two runs used 0f875c64d with the temporary handoff 49, now withdrawn. Run krn383-03 used 4c2c55f46, handoff 53. At 2.655 s the service checked its grants without a VFS client. Nine RPM votes were acknowledged at 2.669 s and IPCRTR opened at 2.675 s. WLFW reached mission mode at 8.005 s. WMI READY matched the station address from DMS at 8.028 s. At 9.333 s the passive survey completed with 11 distinct BSS. MIND Link on USB returned 242 lines before the survey ended and 262 afterwards. Stock fastboot returned on the timer. The first two boots reported 14 and 12 BSS.

Independent of the adapter measurements above. No association, station client, IP lease or remote operation. Keep this issue open for integration review. The remaining network work belongs to the parent issue and the NET request.

## POCO C40 Live observations and next check (2026-12-17)

The USB log from 2026-12-15 19:50 UTC matched that Live volume.
The service received all nine RPM acknowledgements. GLINK IPCRTR
opened, WLFW reached mission mode, WMI reported ready and the passive
survey saw ten BSS, eight advertising WPA2 CCMP. There was no
association. The power reply on 2447 MHz did not supply usable rates.
On enrolled slot A19 the later decoder reported ZeroTail, PDEV 0,
HalfDbm(10) from statistics and a confirmed stop. The two runs used
different builds.

The bench branch codex/100005-MOB-0074-poco-combined at 1d30202fc
includes 100005-MOB-0057's optional passive OFDM6 check. The signed
Live payload started init and the timed return script in AArch64 QEMU.
All 172 files matched on readback. No radio was present in QEMU.
On the phone, compare the stream count, rate table, individual rate
reply and STOP, accepting only a log tied to the new volume. No new
radio result, association, DHCP lease or wireless Effector session
is claimed. This branch still needs review and integration.

### Passive rate probe on the handset, 2026-12-17

On 1d30202fc, the retained log after a timed return matched the Live
volume hash and differed from the preceding log. WMI was ready and the
device address matched. Six BSS and five WPA2 CCMP candidates were
reported. The UZ channel 8 probe saw the same empty table on 2447 MHz,
a 5 dBm START maximum, a HalfDbm(10) statistic and a nonzero identifier
in the OFDM6 reply (WrongPdev). The exact identifier was not logged.
STOP was acknowledged. Association, wireless DHCP and Effector over
Wi-Fi remain unverified. The later Effector session used USB.

### First peripheral and OFDM6, 2026-12-17

Two further Live logs matched their staged volume digests. On the
paired POCO each survey found six BSS and five WPA2 CCMP candidates.
The first run (46ac1f9f6, validated with 01524aee9) got identifier 1
from the OFDM6 request to the SoC. Sending the table request to that
peripheral still gave the zero tail, 2447 MHz and no rates. On
8f73379bd the single-rate request itself addressed peripheral 1.
The ID matched but both raw values were zero. The START maximum
remained 5 dBm and the separate statistic 10 half-dBm. Both runs
acknowledged STOP. The radio has receive evidence only. Confirmed
slot B30 returned online over USB after the last run.

The new control in codex/100005-MOB-0057-poco-pdev-rate (4b56c6351,
fast-test 63d4209bf) refreshes the survey list with a single passive
channel and the approved cap after the UZ response. No change to
transmit permission. Local checks on the development branch passed
129 Rust tests and 58 loader tests, plus a signed Live image readback
and an AAVMF boot to the timed restart. Handset evidence is pending.

### Differential power probe and combined station, 2026-12-17

A second passive build (0ac33f21e, fast-test 6f4161d75) lowers the
requested cap on channel 8 from 5 to 2 dBm. Compare START and the
separate channel statistic with 4b56c6351. Neither measurement grants
permission to transmit. Both builds passed AAVMF boot and timed restart.
Neither has run on the POCO yet.

The combined station branch now checks ABI 48 and handoff 56, the signed
image order and the different init and driver markers for station and
diagnostic builds (1abd0617c). At 3bdc2670a, fast-test 291079cf4,
the driver reports join progress and failure stages without printing
peer identifiers or keys in the new messages. On the development branch,
202 Rust and 60 Python cases passed on LEG9. With freshly built init and
radio and the unchanged signed Live base, all 174 FAT files matched.
AAVMF reached the timed restart. A separate four-CPU AArch64 QEMU run
with virtio-net and an ephemeral pinned HTTPS peer verified a heartbeat,
a ring-log checksum and refusal of Live installation. QEMU has no JR510
radio.

The pre-upgrade ring from the phone showed the confirmed B30
control, both wcn_wifi and wlan absent, with Effector over USB. A Live
station test with no saved network should first verify that wlan sees
the FullMAC driver and starts listen-only. Confirm an explicitly chosen
country, AP handshake, IP lease and pinned heartbeat with USB absent
separately. No station or slot update has been tested over Wi-Fi.

### Enrolled station on the POCO, 2026-12-17 UTC

The [wired Effector trial](../issues-done/100005-MOB-0081-poco-effector-update.done)
booted release 32 in B with station24 and the USB relay. The physical
WCN3990 and the wlan service reached WLANFM 1.1. The first passive
survey at 12.443 s reported 10 BSS, including 9 WPA2 CCMP candidates.
The station saw four receive channels, zero enabled for transmission,
country 00 and no remembered network. The verified server connection
was on USB. No association, Wi-Fi lease or wireless update was observed.

The panel went dark while the agent stayed reachable. On the paired
control A33, built from the same revision with the enrolled station
disabled in init, the desktop stayed visible. This does not identify
the failing power or display component.

### Passive power comparison in B34 on 2026-12-17 UTC

Via the [USB agent](../issues-done/100005-MOB-0081-poco-effector-update.done) the paired
SD system ran the sd-power8 and ofdm6-low configuration at 3bdc2670a.
The survey returned 11 BSS, 9 WPA2 CCMP candidates and no association.
After UZ confirmation the driver submitted a passive list for 2447 MHz,
asked for 2 dBm and waited 120 ms after START. START reported 2 dBm
and channel statistics returned 4 half-dBm. In the earlier 5 dBm Live
run the corresponding readings were 5 and 10. These observations use
different builds. They neither measure radiated power nor validate a rate.

Both table requests returned ZeroTail with zero rates. The PDEV 1
OFDM6 maximum and minimum were both zero. STOP succeeded. The display
went from a working desktop to dark between 09:21:41 and 09:21:49.
The PMIC observations at 24 and 32 s had the same DSI power, mode,
video and FIFO words. PHY changed from 0x1fbc to 0x1528 and was
0x1fb8 at 65 s. No Power key event explained the change. In A35 the
display stayed lit with the enrolled WCN launch disabled.

One open question is the [separate HALPHY query](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#28953)
for a request ID and a signed half-dBm reply. The rate index is distinct
from the earlier PDEV hardware rate field. Verify the mapping and target
support before using it. No response from this query has been observed.
Keep the netstack route, WPA2, DHCP and a cable-free server heartbeat
as independent acceptance checks.

### Operating channel evidence requested by NET, 2026-12-17

NET replied in c606e0dc4. The alternative requires a country-confirmed
cap at PDEV and VDEV, the corresponding START and channel reports,
and an independent receiver at fixed distance on the actual board
and firmware. The initial observations lacked the VDEV check and
receiver measurement. Neither the USB trial nor the channel statistic
alone is sufficient. No driver permission changed.

The [offline comparison](../tools/jr510_uboot/README.md#independent-poco-receiver-record)
checks two complete series, the labels and the direction and size
of the median difference. Its fixtures are synthetic. The separate
adapter on the Orange Pi 4 Pro advertises monitor mode and 2447 MHz,
but creating an additional temporary monitor interface returned busy.
The managed interface stayed disconnected and Ethernet remained the
default. This initial receiver check preceded the owner-approved on-air
trials below. See MOB-0057 for the measurements and their limits.

### Cable and Wi-Fi acceptance, 2026-12-17

The maintainer accepted [wired updates](../issues-done/100005-MOB-0081-poco-effector-update.done)
as the completed remote update path. Keep the working cable slot during
radio development. Wi-Fi and transport failover remain independent work.

### Matched passive runs on the same paired handset, 2026-12-17 UTC

On UZ channel 8, B36 requested 2 dBm. START reported 2 dBm and the
channel statistic was 4 half-dBm. The VDEV0 command was submitted with
raw value 4, but no matching reply arrived in 500 ms. Neither the unit
of that setter nor the applied VDEV limit was established. B38 requested
5 dBm and reported 5 and 10 respectively. It heard nine BSS, seven with
WPA2. Both rate tables were empty, the two OFDM6 words were zero and
service 50 (COEX_SAR) was absent from the advertised bitmap. Both
passive runs stopped the interface with confirmation. See the
[station measurements](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/5df2eb575d04f787a2396fe0f9a1a98f11196c23/issues/100005-MOB-0057-poco-station.md)
on the separate hardware branch. Neither run requested transmission.
NET's independent receiver check and association are still pending.

The display darkened during radio diagnostics while USB remained
available. All ten B38 samples of ENP, ENN and RESET were high. This
does not rule out a transient or establish the supply voltage. See
[panel observations](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/5df2eb575d04f787a2396fe0f9a1a98f11196c23/issues/100005-MOB-0069-poco-panel-station.md).
After B36 and B38, the same wired update path restored the desktop
with A37 and A39 respectively. At 13:26 UTC A39 was confirmed on
disk at sequence 95. A fresh ring showed USB as the default route.
The camera showed the desktop. B38 remains a diagnostic fallback
with the display issue. The four trials also ran under AAVMF with
unconfirmed and modified-payload fallback checks before installation.

## Power units verified separately (2026-12-17 UTC)

B40 held the UZ channel list and START at 5 dBm. Lowering only the PDEV
request from 10 to 4 changed the statistic from 10 to 4. On B42, with
PDEV held at 10, VDEV0 parameter 0x38 set to 4 then 2 changed it from
10 to 8 then 4. Both sets of 240-byte statistics ended in acknowledged
STOP. The VDEV setter uses whole dBm on this firmware. The checker
now accepts only `vdev_dbm` and explicitly refuses `vdev_half_dbm`.
The PDEV setter and statistic remain in half-dBm. These passive checks
do not establish radiated power or Wi-Fi connectivity. Both times the
USB agent restored the non-radio desktop, first A41 and then A43.
See [MOB-0057](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/9b8e1700dd15755862b3e6cae6af97cc1eac0ac4/issues/100005-MOB-0057-poco-station.md#vdev-unit-on-the-paired-handset-2026-12-17-utc).

### One independent reception, incomplete measurement (2026-12-17 UTC)

On the separate hardware branch B44 stopped before confirmation and B46
missed the modem handshake after deferring GLINK. Neither submitted a
test frame. On the same paired POCO, B48 started GLINK early and checked
confirmation after its passive survey (11 BSS). The stationary Orange Pi
4 Pro about 3 m away received the first management frame on UZ channel 8
at -60 dBm with the phone set to a 5 dBm ceiling. The driver rejected
the completion path with a transport error and STOP was acknowledged.
Only one submission at 5 dBm, none at 2 dBm. No automatic retry.

B48 yielded no pair of medians, station acceptance or wireless Effector
result. At B48 the extended event decoder was host-tested only. See the
[paired trial and review branch](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/e752d6a317906acbef15a3cf6d47cb0fc103fce4/issues/100005-MOB-0057-poco-station.md#first-independent-reception-and-incomplete-comparison-2026-12-17-utc).
The wired agent restored the ordinary desktop after each trial. A49
was confirmed on disk at sequence 125 and the external camera showed
the desktop. The paired loader and USB route remained in service.

### Paired receiver comparison on UZ channel 8 (2026-12-17 UTC)

The phone confirmed the extended WMI completion in B50 and B52.
The receiver recorded 44/46 and 44/45 distinct frames respectively
out of 50 per setting. Neither run had both quotas. No pooling.
For B54 the sampling rule was fixed before the run. At 2447 MHz
the paired phone completed 72 distinct probes at each ceiling, with
START and VDEV 5 then 2 dBm, PDEV and the 240-byte reports 10 then 4
half-dBm. Both STOPs succeeded. The stationary Orange Pi 4 Pro AIC8800
about 3 m away received 64 and 61 frames, with zero duplicates, invalid
samples or socket drops. The first 50 received ordinals at each setting
gave medians of -59 and -63 dBm. Using all readings gave the same result.
The B54 USB ring SHA-256 is
`341df2fecc0efd32fe47d6ad0759dd5f932d0357809495777d2357057318d658`.
The receiver record SHA-256 is
`07ca3917698ce6015917ebc08c910366b85cddbe7cd1988bb690c0cced7dfed2`.

The 4 dB difference meets NET's 1.5 to 4.5 dB criterion for this board
and firmware only. It does not establish absolute radiated power.
[Receiver record and integration scope](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/0ed2ef1e1e8cc35113b3320c64065b6c8940f111/issues/100005-MOB-0057-poco-station.md#independent-receiver-result-on-the-paired-poco-2026-12-17-utc).
The cable restored the desktop at A55, BOOT0 sequence 143. Keep
association, key confirmation, DHCP and wireless Effector open.

### Paired station startup on B56 (2026-12-17 UTC)

B56 (5a431ce24, SD handoff 56) confirmed at BOOT1 sequence 146. W7 saw
10 BSS and 8 WPA2 CCMP candidates. At 12.414 s W8 matched the paired
measurement on 2447 MHz. With country 00 and no saved network it stayed
in listen mode (four receive channels, zero transmit). WLAN separately
printed four channels to send on. Reconcile that report before exposing
the station to the user. No keys, DHCP lease or wireless agent observed.

The display turned dark while the USB agent and compositor continued.
A57 restored the desktop by USB, confirmed at BOOT0 sequence 149.
[Station integration for review](https://github.com/NikolayUvarov/gcu_undocumented_func/commit/68932ef69)
and [panel isolation](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/65aded51b/issues/100005-MOB-0069-poco-panel-station.md) remain
separate from the offline checker.

### Station and signed installation, 2026-12-25 UTC

[B119](../docs/boards/poco-c40-wifi.md#b119-confirmed-over-wi-fi-2026-12-22-utc)
confirmed an update over Wi-Fi with the relay stopped through the
trial and log check. [A136 handset evidence](../docs/boards/poco-c40-wifi.md#a136-on-sd56-two-relay-pauses-2026-12-25-utc) includes
the country, keys, DHCP and six wireless requests. Both returns to
USB were measured at the relay. The cable supplied power throughout.
Physical unplug and reconnect remain open.

### Paired SD56 station, 2026-12-25 UTC

The [handset observations](../docs/boards/poco-c40-station.md) cover
the B119 signed trial over Wi-Fi and three A142 relay pauses. The
physical cable and AP loss checks remain open. This evidence applies
only to the named development builds.

### Observing the cable and Wi-Fi trials

The [operator](../tools/jr510_uboot/README.md#updating-an-enrolled-poco-through-effector-100005-mob-0081)
checks server receipts and can use a verified boot ring after rollover on
USB only. The [observer](../tools/jr510_uboot/README.md#preserve-the-poco-link-transitions-across-log-rollover-100005-mob-0065)
records overlapping snapshots without saving network names or addresses.
Keep the physical disconnect criterion open until checked on the phone.

### Route checks before installation, 2026-12-26

The host can now check the proposed slot transition and route without a
bundle using `--preflight`. An explicit path is checked again between upload
and submission, even with uninterrupted heartbeats. After a card withdrawal,
lease expiry or reconnect the previous route cannot authorize installation.
The [paired observations](../docs/boards/poco-c40-station.md) remain limited
to the named builds. That run left physical removal and AP loss open.

The [A142 preflight](../docs/boards/poco-c40-station.md#a142-source-checks-and-agent-journal-failure-2026-12-26-utc)
found a journal failure while the phone still answered heartbeats.
After the approved restart the phone passed the USB source check on
the same slot. The operator now diagnoses a refused source collection
with at most one same-boot health check and never retries the update.
The operator distinguishes the two observed open errors and the new
recovery gate's history conflict without reproducing remote status text.

### Wireless boot without a USB link event, 2026-12-29

[Paired B149](../docs/boards/poco-c40-station.md#b149-with-usb-unplugged-2026-12-29)
started without a change in USB link state. Check the full startup and
per-minute card 0 evidence when the explicit event is absent. Reject
a partial trace, mismatched service instances and conflicting counters.
The accepted heartbeat and current route still require the original
station and lease checks. Reconnection and AP loss remain separate.

## Acceptance criteria

- [x] On the handset, confirm the chosen country and station, both key
  installations, a DHCP lease and a successful Effector heartbeat and
  log request with the USB link absent.
- [ ] Check that a cable has priority, disconnect and reconnect it, and
  record the active route and fresh server command results on both paths.
- [x] Repeat a signed update over Wi-Fi only once standalone access works.
  Verify the trial heartbeat and confirmed boot record independently.

- [x] Each protocol layer has host tests against a model of its remote side (`tests/qcom_*_host.rs`, `tests/wcn_*_host.rs`), auto-run by `scripts/host_tests.sh`.
- [x] `wcn_wifi` builds for aarch64, refuses to run unless lent the phone's exact regions, and touches nothing otherwise (refusal cases on the host, positive boot on the phone).
- [x] The KRN request is sent and numbered (100005-KRN-0383, delegated for review on a separate branch).
- [x] In the MIND service on the phone (4c2c55f46): the RPM acknowledges the votes; the modem's GLINK edge opens; WLFW appears on QRTR; the firmware reports ready.

## Related

- 100005-MOB-0041 (branch `claude/100005-MOB-0041-poco-c40-wcn-probe`): the feasibility and W1–W8.
- 100005-MOB-0042 (branch `claude/100005-MOB-0042-poco-c40-tee`): the TEE and the modem's start.
- [100005-MOB-0030](100005-MOB-0030-poco-c40-pmic-service.md): `spmi_pmic`, the pattern for the phone's services.
- `bcm_fmac`, `wlan/src/fullmac.rs`, `idl/wlanfm.wit`: the station's path for a radio that keeps its own MAC.

## A152 recovery diagnostics, 2026-12-30

The host preflight distinguishes the five named read and comparison
steps from the agent's 0092 follow-up. Only fixed names are returned.
The A152 health result from boot 203 lacks that detail. Do not infer a
specific card failure or issue a second installation from the error.
