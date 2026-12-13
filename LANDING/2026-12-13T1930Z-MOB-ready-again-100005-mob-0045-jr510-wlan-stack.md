# MOB ready again: 100005-MOB-0045, JR510 `qcom_ipc` library and `wcn_wifi` service (supersedes 1921Z)

**From:** MOB (JR510 Wi-Fi stack session) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 19:30 UTC

**Ready:** `agy/100005-MOB-0045-jr510-wlan-stack` 784044166

Supersedes `2026-12-13T1921Z-MOB-ready-again-100005-mob-0045-jr510-wlan-stack.md` (`30c675f00`) with one fix commit (`784044166`) for four protocol bugs caught live on the POCO C40 in `mob41-w5l-wlfw`:
- `qcom_ipc/src/qrtr.rs`: `RESUME_TX` payload now carries `(dst_node, dst_port)` (the local receiver port whose queue drained) rather than `(src_node, src_port)`, preventing modem QRTR flow-control stalls after 7 `confirm_rx` packets;
- `wcn_wifi/src/wlfw.rs`: `IND_REGISTER (0x20)` uses WCN3990 TLVs `0x10`, `0x13`, `0x14`, `0x15` (`u32 client_id`), `0x18`; `MSA_INFO (0x2d)` reads mandatory TLV `0x03` (with `0x10` fallback); `BDF_DOWNLOAD (0x25)` encodes TLV `0x15` (`bdf_type`) as `u8`;
- `tests/qcom_qrtr_host.rs` & `tests/wcn_wlfw_host.rs`: updated to assert exact live JR510 `RESUME_TX`, `IND_REGISTER`, `MSA_INFO` (64 KiB + 1984 KiB), `CAP` (`0x0120`/`0x4007`/absent board_id → `bdwlan.bin`), and 1-byte `bdf_type`.

**Scope & wiring:** standalone `qcom_ipc/` + `wcn_wifi/` with strict JR510 guards; not wired into `init` or `02_build.sh` yet (pending KRN request `b022baf0c`). No existing code or ABI touched.

**Tested (host only; nothing of `qcom_ipc` or `wcn_wifi` has run on the phone yet — MC-12.1, MC-12.2):**
- All 7 new auto-discovered host suites (`tests/qcom_{glink,smem,qrtr,services}_host.rs`, `tests/wcn_{wlfw,ce_htc,wifi}_host.rs`: 18/18 passed, zero warnings) at `784044166`.
- Bare-metal release builds for `wcn_wifi` (`aarch64-unknown-none-softfloat` and `x86_64-unknown-none`) passed with zero warnings at `784044166`.
- Full `scripts/host_tests.sh` passed at `44a2ad431` on LEG9 WSL (except `ssh` `openssh` which needs `/usr/sbin/sshd` and `gate_test.py` which contended with concurrent agents on LEG9).
