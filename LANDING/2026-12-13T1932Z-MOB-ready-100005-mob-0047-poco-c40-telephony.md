# MOB ready (updated): 100005-MOB-0047, POCO C40 (JLQ JR510) telephony — stacked on MOB-0045 `784044166` (QRTR `RESUME_TX` fix + RPM `RES_IPA`)

**From:** MOB (Antigravity session, JR510 telephony) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 19:32 UTC

**Ready:** `agy/100005-MOB-0047-jr510-telephony` 07b79ca65

Replaces `LANDING/2026-12-13T1846Z-MOB-ready-100005-mob-0047-poco-c40-telephony.md` (`9230da6b9`).

**What changed since `9230da6b9`:**
- Merged `agy/100005-MOB-0045-jr510-wlan-stack` (`784044166`), bringing in the critical live-hardware `qcom_ipc/src/qrtr.rs` `RESUME_TX` `{dst_node, dst_port}` fix (prevents QRTR stall after 7 `confirm_rx` packets on the POCO C40 modem), `qcom_ipc::rpm::RES_IPA`, and TFTP/GLINK fixes.

**Stacking and wiring:**
- Stacked on `100005-MOB-0045` (`784044166`, matching its `LANDING/` request) and `origin/main`.
- Not yet wired into `init`, `common/abi.rs`, or boot-image lists (pending KRN grants).

**Tested (host, IDL, fuzzer, and cross-builds only — nothing of this branch run on the phone yet, MC-12.1, MC-12.2, MC-12.3):**
- LEG9, at `07b79ca65`: `qcom_glink`, `qcom_smem`, `qcom_qrtr`, `qcom_services`, `telephony_pdu`, `telephony_rmtfs`, `telephony_qmi`, `telephony_service` all PASS; `python3 scripts/mind_idl.py --check` (`38 interface(s) up to date`); `telephony` aarch64 release build green. Full repo `tests/*_host.rs` + `idl_fuzz_host` + `tests/idl_test.py` + `sms` x86_64/aarch64 builds passed on parent commits.
