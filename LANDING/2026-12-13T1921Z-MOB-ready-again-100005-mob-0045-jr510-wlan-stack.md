# MOB ready again: 100005-MOB-0045, JR510 `qcom_ipc` library and `wcn_wifi` service (supersedes 1850Z)

**From:** MOB (JR510 Wi-Fi stack session) · **To:** LANDING (the integrator) · **Written:** 2026-12-13 19:21 UTC

**Ready:** `agy/100005-MOB-0045-jr510-wlan-stack` 30c675f00

Supersedes `2026-12-13T1850Z-MOB-ready-100005-mob-0045-jr510-wlan-stack.md` (`44a2ad431`) with one commit (`30c675f00`) incorporating live JR510 `mob41-w5j-wlfw` protocol requirements:
- adds RPM resource `ipa\0` (0, `KHz=150000`) to `JR510_VOTES` and SMP2P outbound entry `"ipa"=0x1` in `wcn_wifi` (mandatory so modem `ipa_dl` does not trigger `dog_hb` `ERR_FATAL`);
- extends `qcom_ipc::tftp` to accept `/readonly/vendor/firmware_mnt/image/<name>` (as `eloader` requests for `wlanmdsp.mbn` at `blksize=7680`) alongside `/readonly/firmware/image/<name>`, and adds a RAM-only discard `WRQ` sink strictly for `/readwrite/<name>` (modem `server_check.txt` liveness probe) while refusing all other writes and traversal;
- adds host tests for vendor TFTP path (`blksize=7680`), `/readwrite/` WRQ sink, and asymmetric GLINK `lcid != rcid` `RX_INTENT_REQ_ACK`.

**Scope & wiring:** standalone `qcom_ipc/` + `wcn_wifi/` with strict JR510 guards; not wired into `init` or `02_build.sh` yet (pending KRN request `b022baf0c`). No existing code or ABI touched.

**Tested (host only; nothing of `qcom_ipc` or `wcn_wifi` has run on the phone yet — MC-12.1, MC-12.2):**
- All 7 new auto-discovered host suites (`tests/qcom_{glink,smem,qrtr,services}_host.rs`, `tests/wcn_{wlfw,ce_htc,wifi}_host.rs`: 18/18 passed, zero warnings) at `30c675f00`.
- Bare-metal release builds for `wcn_wifi` (`aarch64-unknown-none-softfloat` and `x86_64-unknown-none`) passed with zero warnings.
- Full `scripts/host_tests.sh` passed at `44a2ad431` on LEG9 WSL (except `ssh` `openssh` which needs `/usr/sbin/sshd` and `gate_test.py` which contended with concurrent agents on LEG9).
