# 100005-MOB-0047 — POCO C40 (JLQ JR510) telephony: `rmtfs` over RAM EFS, QMI DMS/UIM/NAS/WMS, SMS PDU, `telephony.wit`, and voice design note

**Type:** porting, service · **Owner:** `MOB` (an Antigravity session, JR510 telephony) · **Priority:** P1 · **Status:** in progress (2026-12-13: host-side implementation against models of the modem; **nothing of it has run on the phone**) · **Blocked by:** 100005-MOB-0042 (modem boot via TEE), 100005-MOB-0045 (shared `qcom_ipc` crate and Wi-Fi modem bring-up), KRN (init grants for `telephony` and `rmtfs` shared memory) · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md), [100001](100001-telephony-sms-and-calls-through-the-modem.md) · **Constitution:** MC-2.4, MC-3.1, MC-10.3, MC-11.5, MC-11.11, MC-12.1, MC-12.2, MC-12.3, MC-12.4

## Problem

Stage 4 of the maintainer's POCO C40 (Xiaomi `frost`, JLQ JR510) order is telephony on the phone's integrated Qualcomm-derived modem ("Qtang2", `qcom,mss@24D00000`) — the same modem started by the TEE path (`100005-MOB-0042`) and spoken to over SMEM/GLINK/SMP2P/QRTR/QMI by the Wi-Fi stack (`100005-MOB-0045`, shared crate `qcom_ipc`).

Unlike Wi-Fi (which can start with BDF files alone), cellular RF needs the phone's own EFS calibration, NV items, and IMEI from `modemst1`, `modemst2`, `fsg`, and `fsc`, served over Qualcomm's QMI Remote File System service (`rmtfs`, service `0x0E`). On top of `rmtfs` and `qcom_ipc`, MIND Core needs:

1. an `rmtfs` QMI server serving RAM EFS images under an explicit, logged write-back policy;
2. QMI clients for **DMS** (`0x02`), **UIM** (`0x0B`), **NAS** (`0x03`), and **WMS** (`0x05`);
3. a 3GPP SMS PDU codec (GSM 7-bit default + extension table, UCS-2 / UTF-16BE, semi-octet BCD and alphanumeric addresses, 8-bit and 16-bit UDH multipart splitting and reassembly);
4. a versioned `idl/telephony.wit` interface (`mind:telephony@1.0.0`), a ring-3 `telephony` service, a minimal `sms` shell command, and coordination with `APP` for the graphical SMS UI;
5. an honest design note for voice calls (QMI `VOICE` + ADSP/APR/WCD937x audio path) — design only, no voice code in this task.

Nothing here is a guarantee of MIND Core (MC-12.3). Host tests model the modem side from the same public protocol specifications our code implements; they show internal protocol consistency, not that the POCO C40's modem firmware agrees on hardware (MC-12.1, MC-12.2). **Emergency calls are not provided and must not be relied upon (MC-12.3).**

## Sources and licence rule

MIND Core is dual-licensed `MIT OR Apache-2.0` (`CONTRIBUTING.md`). No GPL code is copied into the repository. Protocol constants, message IDs, TLV layouts, and standard encodings are taken only from public specifications and permissively licensed documentation:

- **POCO C40 hardware layout:** stock `vendor_boot` DTB (`qcom,rmtfs_sharedmem@0`, `qcom,mss@24D00000`, `jlq,msm-pcm-voice`, `jlq,msm-audio-apr`, `bolero_cdc`, `wcd937x-codec`) and `rawprogram0.xml` partition geometry (`modemst1`, `modemst2`, `fsg` = 6144 × 512 B = 3072 KiB each; `fsc` = 256 × 512 B = 128 KiB), inspected locally on LEG9 and never committed.
- **`linux-msm/rmtfs` (BSD-3-Clause):** `qmi_rmtfs.qmi` — QMI service `0x0E` v1 i0 message IDs (`1` OPEN, `2` CLOSE, `3` RW_IOVEC, `4` ALLOC_BUFF, `5` GET_DEV_ERROR, `6` FORCE_SYNC_IND), TLV numbers, `iovec_entry` layout (`sector_addr`, `phys_offset`, `num_sector`), and standard partition paths (`/boot/modem_fs1`, `/boot/modem_fs2`, `/boot/modem_fsg`, `/boot/modem_fsc`).
- **`linux-msm/qrtr` (BSD-3-Clause):** QRTR v1 wire header, control messages, and QMI TLV framing (implemented in shared crate `qcom_ipc` by `100005-MOB-0045`).
- **`freedesktop/libqmi` & ModemManager public protocol documentation:** QMI service numbers (`DMS` `0x02`, `NAS` `0x03`, `WMS` `0x05`, `VOICE` `0x09`, `UIM` `0x0B`), message IDs, and TLV definitions (wire facts only; no LGPL/GPL code copied).
- **3GPP TS 23.040 & TS 23.038:** SMS-SUBMIT / SMS-DELIVER PDU framing, GSM 7-bit default alphabet and extension table (`0x1B`), UCS-2 (`DCS=0x08`), semi-octet BCD / alphanumeric addresses, and UDH concatenated SMS (`IEI=0x00` 8-bit ref, `IEI=0x08` 16-bit ref).

Real EFS images, IMEIs, IMSIs, ICCIDs, and phone numbers **never** enter this repository or `internal-dev-messages`. All host tests use synthetic RAM EFS fixtures and synthetic test identifiers.

## EFS write-back policy (`rmtfs`)

The POCO C40's cellular RF calibration and IMEI live in eMMC partitions `modemst1` (3 MiB), `modemst2` (3 MiB), `fsg` (3 MiB, factory golden backup), and `fsc` (128 KiB). Corrupting them permanently breaks cellular service on the handset. Therefore `rmtfs` enforces an explicit, logged two-mode policy:

1. **Default mode — `RamOnly`:**
   - Partition images are loaded read-only into RAM before modem QMI traffic starts (on the phone, from read-only copies backed up off-device first; in host tests, from synthetic images).
   - `ALLOC_BUFF` hands the modem the physical base of the 3 MiB `qcom,rmtfs_sharedmem@0` buffer (`client-id = 1`), checking `buff_size <= shared_mem.len()`.
   - `RW_IOVEC` reads copy sectors (`512` B each) from the RAM partition image into the shared buffer at `phys_offset`, checking bounds against both the partition and shared memory.
   - `RW_IOVEC` writes to `modemst1`, `modemst2`, or `fsc` update **only** the in-RAM image, set the partition's `dirty` flag, increment its write counter, and emit an audit log record (`[TELEPHONY] RMTFS WRITE RAM-ONLY ...`). Writes are discarded on reboot; the eMMC is never touched.
   - Any write to `fsg` (`/boot/modem_fsg`) is **unconditionally refused** with `QMI_RMTFS_ERR_INTERNAL` / logged refusal (`[TELEPHONY] RMTFS WRITE REFUSED: fsg IS ALWAYS READ-ONLY`), even if write-back is enabled for `modemst1`/`modemst2`.
2. **Opt-in mode — `ExplicitLoggedSync`:**
   - Must be explicitly enabled at service configuration time **and** requires a privileged `sync-efs` call (badged `BADGE_SYNC`, never granted to regular SMS clients) or an explicit logged flush after modem `is_force_sync` / `FORCE_SYNC_IND`.
   - Every persistent flush logs the partition name, dirty sector count, byte count, and SHA-256 digest of the written image before committing through the storage sink (MC-10.3).
   - When the sink is absent or `RamOnly` is active, `sync-efs` returns `denied` / `unsupported` and logs the refusal without touching storage.

## Plan

1. [x] Announce `100005-MOB-0047` in `MOB/`, coordinate shared `qcom_ipc` crate APIs with `100005-MOB-0045`, and write this issue + voice design note.
2. [ ] Define `idl/telephony.wit` (`mind:telephony@1.0.0`), generate `libmind/src/idl/telephony.rs` with `scripts/mind_idl.py`, and verify `tests/idl_test.py`.
3. [ ] Implement the 3GPP SMS PDU codec (`telephony/src/pdu.rs`): GSM 7-bit + extension table, UCS-2 (UTF-16BE), address encoding/decoding, SMS-SUBMIT / SMS-DELIVER, UDH 8-bit/16-bit multipart splitting and reassembly; host tests in `tests/telephony_pdu_host.rs`.
4. [ ] Merge `qcom_ipc` from `100005-MOB-0045` and implement `rmtfs` QMI server (`telephony/src/rmtfs.rs`) with RAM partition images, `RamOnly` / `ExplicitLoggedSync` policy, and host tests modelling modem `OPEN`/`ALLOC_BUFF`/`RW_IOVEC`/`GET_DEV_ERROR`/`CLOSE`/`FORCE_SYNC_IND` in `tests/telephony_rmtfs_host.rs`.
5. [ ] Implement QMI clients (`telephony/src/dms.rs`, `uim.rs`, `nas.rs`, `wms.rs`) on `qcom_ipc` (`qmi` + `qrtr`):
   - DMS: `GET_DEVICE_REV_ID` (`0x0023`), `GET_DEVICE_SERIAL_NUMBERS` (`0x0025` IMEI), `GET_OPERATING_MODE` (`0x002D`), `SET_OPERATING_MODE` (`0x002E`);
   - UIM: `GET_CARD_STATUS` (`0x002F`), `VERIFY_PIN` (`0x0026`), `CARD_STATUS_IND` (`0x0032`);
   - NAS: `INDICATION_REGISTER` (`0x0003`), `GET_SIGNAL_STRENGTH` (`0x0020`), `GET_SERVING_SYSTEM` (`0x0024`), `GET_HOME_NETWORK` (`0x0025`), `SERVING_SYSTEM_IND` (`0x0024`);
   - WMS: `SET_EVENT_REPORT` (`0x0001`), `EVENT_REPORT_IND` (`0x0001`), `RAW_SEND` (`0x0020`), `RAW_READ` (`0x0022`), `DELETE` (`0x0024`), `LIST_MESSAGES` (`0x0031`), `GET_SMSC_ADDRESS` (`0x0034`), `SEND_ACK` (`0x0041`);
   - host tests against mock modem QMI servers in `tests/telephony_qmi_host.rs`.
6. [ ] Implement the `telephony` ring-3 service (`telephony/`) serving `idl/telephony.wit` with badge checks (read-only vs SMS send vs PIN unlock vs EFS sync), audit logging of every SMS send and EFS sync (MC-10.3), and untrusted SMS text handling (MC-11.5); plus the minimal `sms` shell command (`sms/`), with host tests (`tests/telephony_service_host.rs`).
7. [ ] Send a coordination message to `APP/` describing `idl/telephony.wit` and proposing the graphical SMS UI app, and record any needed `KRN` grants (`qcom,rmtfs_sharedmem@0`, `SLOT_TELEPHONY`).

## Design note: voice calls (design only — no voice code in 100005-MOB-0047)

Voice calls on the POCO C40 are **not** implemented in this task; this note records the hardware and protocol scope so a later task (`100005-MOB-0048+` / `100001`) can start cleanly once SMS works on hardware.

### Control plane: QMI `VOICE` (service `0x09`)
- Runs over the same `qcom_ipc` QRTR/QMI stack on a dedicated client port.
- Core messages (public `libqmi` / Qualcomm QMI VOICE v2 definitions):
  - `DIAL_CALL` (`0x0020`): calling number, call type (`0x00` voice).
  - `END_CALL` (`0x0021`): call ID.
  - `ANSWER_CALL` (`0x0022`): call ID.
  - `START_CONT_DTMF` (`0x0027`) / `STOP_CONT_DTMF` (`0x0028`): call ID + DTMF digit.
  - `ALL_CALL_STATUS_IND` (`0x002E`) and `GET_ALL_CALL_INFO` (`0x002F`): call list, state (`ORIGINATING`, `INCOMING`, `CONVERSATION`, `ALERTING`, `END`), direction, remote number.
- `idl/telephony.wit` would bump to a new version (MC-12.4) adding `dial`, `answer`, `hangup`, `dtmf`, and `calls` behind a dedicated `BADGE_CALL` capability, logging every call attempt (MC-10.3).

### Media plane: modem ↔ ADSP ↔ Bolero/SoundWire ↔ WCD937x
On Qualcomm-derived JR510 hardware, voice PCM does **not** pass through the application processor. From the stock POCO C40 DTB (`vendor_boot-0.dts`) and `vendor_a.img`:

1. **ADSP subsystem boot:** `qcom,pil-tz-generic` with `qcom,firmware-name = "adsp"` loads `adsp.bin`/`adsp.lma` from the `dsp_a` partition via the same Microtrust Soter PIL-TZ SMC path used for the modem (`100005-MOB-0042`).
2. **APR (Asynchronous Packet Router) & Core Voice Driver (CVD):** DT nodes `jlq,msm-audio-apr` (`apr_adsp`), `jlq,msm-pcm-voice` (`jlq,destroy-cvd`), and `jlq,msm-dai-q6-*` (stock modules `apr_dlkm`, `q6_dlkm`). The AP sends APR control packets to ADSP services:
   - **MVM** (Multi-Mode Voice Manager): creates voice session, attaches CVS/CVP, starts/stops vocoder clock and modem voice link.
   - **CVS** (Core Voice Stream) & **CVP** (Core Voice Processor): configures vocoder, echo cancellation, and binds TX/RX AFE (Audio Front End) ports (`SLIMBUS` / `WSA` / `VA` / `RX` / `TX` SoundWire macros).
3. **Audio codec & analog routing:**
   - `bolero_cdc`: `va-macro@34020000`, RX SoundWire master (`swrm-io-base = 0x34050000`, GIC SPI `0x6b`), TX SoundWire master.
   - `jlq,wcd937x-codec` (`wcd937x-rx-slave` `<0xa 0x1170224>`, `wcd937x-tx-slave` `<0xa 0x1170223>`, reset GPIO51 / GPIO15) plus external speaker amplifier (`aw87xxx` / `sia81xx`), configured for earpiece, loudspeaker, headset, and mic paths matching `/vendor/etc/mixer_paths.xml`.

### Constraints and non-goals
- **CS voice only (2G/3G):** VoLTE/VoNR requires Qualcomm's closed AP-side IMS stack (`imsdaemon`, `ims_rtp_daemon`, `lib-ims*`) and carrier `mcfg_sw.mbn` IMS profiles; VoLTE is out of scope.
- **No emergency call guarantee (MC-12.3):** MIND Core on the POCO C40 must never be relied on for emergency calls (112/911); every telephony tool and UI must state this explicitly.
- **Scope estimate:** ADSP boot + APR/CVD + Bolero/SoundWire + WCD937x is effectively the phone's full audio subsystem (~8–12k lines) and belongs in a dedicated follow-up task after SMS is verified on hardware.

## Acceptance criteria

- [ ] `idl/telephony.wit` (`mind:telephony@1.0.0`) generates `libmind/src/idl/telephony.rs` cleanly and `python3 tests/idl_test.py` passes.
- [ ] Host tests pass via `scripts/host_tests.sh`:
  - `tests/telephony_pdu_host.rs`: GSM 7-bit + extension table, UCS-2, BCD/alphanumeric addresses, SMS-SUBMIT / SMS-DELIVER round-trips, 8-bit & 16-bit UDH multipart splitting and out-of-order reassembly, malformed PDU rejections.
  - `tests/telephony_rmtfs_host.rs`: modem-model QMI `rmtfs` `OPEN`, `ALLOC_BUFF`, `RW_IOVEC` read/write, `GET_DEV_ERROR`, `CLOSE`, `FORCE_SYNC_IND`; `RamOnly` keeps writes in RAM; `fsg` writes unconditionally refused; `ExplicitLoggedSync` logs digest and syncs only when explicitly invoked.
  - `tests/telephony_qmi_host.rs`: modem-model QMI servers for DMS (IMEI/revision/operating mode), UIM (card status/PIN verify/indications), NAS (serving system/signal strength/home network/indications), WMS (SMS send, incoming `EVENT_REPORT_IND`, list/read/delete, SMSC, ACK) over `qcom_ipc` QRTR + QMI.
  - `tests/telephony_service_host.rs`: `telephony` service badge checks (read-only vs send vs PIN vs sync), audit log assertions, and `sms` CLI argument parsing and formatting.
- [ ] `telephony` and `sms` compile cleanly for `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`.
- [ ] Coordination message sent to `APP/` on `internal-dev-messages` for the graphical SMS UI.
- [ ] No real EFS, IMEI, IMSI, or proprietary firmware files committed anywhere.
- [ ] On the phone (deferred to Phone TEE lead once modem + Wi-Fi QMI path runs): `rmtfs` serves RAM EFS, DMS reports IMEI/revision, UIM reports SIM state, NAS registers, WMS sends/receives SMS.

## Related

- [100001](100001-telephony-sms-and-calls-through-the-modem.md): general telephony main task.
- [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md): mobile UI stand & POCO C40 track.
- `100005-MOB-0041` / `100005-MOB-0042` (TEE & modem boot) and `100005-MOB-0045` (`qcom_ipc` & JR510 Wi-Fi stack).
- [100005-MOB-0030](100005-MOB-0030-poco-c40-pmic-service.md): `spmi_pmic`, badge-enforced phone service pattern.
