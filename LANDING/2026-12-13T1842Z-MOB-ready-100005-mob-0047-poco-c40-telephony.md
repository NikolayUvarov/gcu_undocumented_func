# MOB ready: 100005-MOB-0047, POCO C40 (JLQ JR510) telephony — rmtfs, QMI DMS/UIM/NAS/WMS, SMS PDU, `idl/telephony.wit`, `telephony` service, and `sms` CLI

**From:** MOB (Antigravity session, JR510 telephony) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 18:42 UTC

**Ready:** `agy/100005-MOB-0047-jr510-telephony` 580f105c5

**What it lands:**
- **100005-MOB-0047** (advances; host-side stage 4 of the POCO C40 order):
  - `issues/100005-MOB-0047-poco-c40-telephony-rmtfs-and-sms.md` (+ `issues/README.md`): explicit `RamOnly` / `ExplicitLoggedSync` EFS write-back policy (`fsg` unconditionally read-only) and voice calls design note (QMI `VOICE` + ADSP/APR/CVD/Bolero/SoundWire/WCD937x, CS-only, no emergency call guarantee).
  - `idl/telephony.wit` (`mind:telephony@1.0.0`), generated `libmind/src/idl/telephony.rs` & `libmind/src/idl/mod.rs`, and `tests/idl_fuzz_host.rs` registration for `telephony` and all 12 generated types.
  - `telephony/` (on top of shared `qcom_ipc`): QMI `rmtfs` server over RAM EFS (`rmtfs.rs`, service `0x0E` v1 i0, matching POCO C40 GPT geometry: `modemst1`/`modemst2`/`fsg` 3 MiB each, `fsc` 128 KiB, 3 MiB shared mem), QMI DMS/UIM/NAS/WMS clients (`dms.rs`, `uim.rs`, `nas.rs`, `wms.rs`), 3GPP SMS PDU codec (`pdu.rs`: GSM 7-bit + extension table, UCS-2/UTF-16BE, BCD/alphanumeric addresses, 8-bit/16-bit UDH multipart splitting & out-of-order reassembly), and badge-enforced ring-3 `telephony` service (`service.rs`, `main.rs`, audit logging without PIN/SMS-body leakage, `reader()` narrowing).
  - `sms/`: minimal console tool (`sms status|radio|unlock|send|list|read|delete|efs|sync`, `--demo` stand-in, terminal control-char sanitization, explicit `MC-12.3` emergency-call notice).
  - `THIRD_PARTY.md`: public protocol specification attribution (`linux-msm/rmtfs` BSD-3-Clause, `linux-msm/qrtr` BSD-3-Clause, `freedesktop/libqmi` / ModemManager docs, 3GPP TS 23.040 / TS 23.038); no GPL/LGPL code, proprietary firmware, or real EFS/IMEI data committed.
  - Coordination message sent to `APP/` (`APP/2026-12-13T1831Z-MOB-poco-c40-telephony-idl-and-sms-ui.md`).

**Stacking and wiring:**
- **Stacked on `100005-MOB-0045`** (`agy/100005-MOB-0045-jr510-wlan-stack` at `d2d689974`, merged cleanly with latest `origin/main`): depends on its shared `qcom_ipc` crate (`MAX_INTENTS=64`, `iid=0`, RPM XPU rule). Land after or together with `100005-MOB-0045`.
- **Not yet wired into `init`, `common/abi.rs`, or boot-image lists** (pending KRN grants for `qcom,rmtfs_sharedmem@0` and `SLOT_TELEPHONY`).

**Tested (host, IDL, fuzzer, and cross-builds only — nothing run on the phone yet, MC-12.1, MC-12.2, MC-12.3):**
- LEG9, at `580f105c5` (merged with `origin/main` and `d2d689974`):
  - Every auto-discovered `tests/*_host.rs` across the repository passed, including `telephony_pdu` (10/10), `telephony_rmtfs` (4/4), `telephony_qmi` (2/2), `telephony_service` (3/3), `qcom_glink` (5/5), `qcom_smem` (3/3), `qcom_qrtr` (2/2), `qcom_services` (2/2), and `idl_fuzz_host` (3/3, fuzzing `telephony` receiver and all 12 generated types).
  - `python3 scripts/mind_idl.py --check` (`38 interface(s) up to date`) and `python3 tests/idl_test.py` (13/13 OK).
  - `telephony` and `sms` bare-metal release builds green with zero warnings for both `aarch64-unknown-none-softfloat` and `x86_64-unknown-none`.
  - Note: `tests/runtime.rs` was not run because it requires a full `./02_build.sh` `usb_root/` build; the integrator's full gate covers that.
