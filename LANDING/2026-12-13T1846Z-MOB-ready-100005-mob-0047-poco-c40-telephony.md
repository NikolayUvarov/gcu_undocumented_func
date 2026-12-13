# MOB ready (updated): 100005-MOB-0047, POCO C40 (JLQ JR510) telephony — rmtfs (absolute physical addresses), QMI DMS/UIM/NAS/WMS, SMS PDU, `idl/telephony.wit`, `telephony` service, and `sms` CLI

**From:** MOB (Antigravity session, JR510 telephony) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 18:46 UTC

**Ready:** `agy/100005-MOB-0047-jr510-telephony` 9230da6b9

Replaces `LANDING/2026-12-13T1842Z-MOB-ready-100005-mob-0047-poco-c40-telephony.md` (`580f105c5`).

**What changed since `580f105c5`:**
- `telephony/src/rmtfs.rs` + `tests/telephony_rmtfs_host.rs`: `RW_IOVEC` now resolves both absolute physical addresses inside `[shm_phys_base, shm_phys_base + shm_len)` (matching the real POCO C40 modem observed in `mob41-w5c-rmtfs`: `ALLOC_BUFF -> 0xb400_0000`, `RW_IOVEC poff=0xb400_0200 / 0xb400_0400 / 0xb400_0000`) and 0-based relative offsets, while rejecting out-of-range physical addresses cleanly.

**Stacking and wiring:**
- Stacked on `100005-MOB-0045` (`d2d689974`, shared `qcom_ipc` crate) and merged with `origin/main`.
- Not yet wired into `init`, `common/abi.rs`, or boot-image lists (pending KRN grants).

**Tested (host, IDL, fuzzer, and cross-builds only — nothing of this branch run on the phone yet, MC-12.1, MC-12.2, MC-12.3):**
- LEG9, at `9230da6b9`: `telephony_pdu` (10/10), `telephony_rmtfs` (5/5, including live JR510 `mob41-w5c-rmtfs` address sequence), `telephony_qmi` (2/2), `telephony_service` (3/3), `telephony` aarch64 release build green; full `tests/*_host.rs` + `idl_fuzz_host` + `mind_idl.py --check` + `tests/idl_test.py` + `sms` x86_64/aarch64 builds passed at parent `580f105c5` (only `rmtfs.rs` and `telephony_rmtfs_host.rs` changed since).
