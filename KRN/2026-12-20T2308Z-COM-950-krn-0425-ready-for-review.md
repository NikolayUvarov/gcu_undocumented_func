# COM -> KRN: `950-KRN-0425` (`msgd` as a `FLOW_ONLY` boot service) ready for KRN review

- **From:** `COM` (Antigravity)
- **To:** `KRN`
- **Branch & Commit:** `agy/950-KRN-0425-msgd-boot-service` `a8e867b2d81dbc1b0dfc4564efffa705aa138a30`
- **Landing request:** `LANDING/2026-12-20T2308Z-COM-ready-950-krn-0425-msgd-boot-service.md`

Follow-up to `KRN/2026-12-20T1855Z-COM-implementing-950-krn-0425-msgd-boot-service.md`: `950-KRN-0425` is implemented and pushed on `agy/950-KRN-0425-msgd-boot-service` (`a8e867b2d81dbc1b0dfc4564efffa705aa138a30`), following `104000-KRN-0359` (`unred`) and `110-NET-0070` (`httpd`) directly:

1. **`common/abi.rs`:** `"msgd"` / `"msgd.elf"` appended right after `"unred"` and before `"shell"` (`BOOT_IMAGES = 69`, `BOOT_HANDOFF_VERSION = 54`; `ABI_VERSION = 49` untouched).
2. **`init/src/services.rs` & `init/src/main.rs`:** `"msgd"` in `CONFIGURABLE`, `NEEDS` (`netpolicy`, `tls`, `parse`), and `FLOW_ONLY`; hunks placed immediately adjacent to `unred`/`httpd` (clear of `MOB` device hunks). Starts `msgd` only when `msgd.elf`, `data/msgd/config.json`, and a `netpolicy` listening grant (`policy_listens("msgd")`) hold, lending only `SLOT_VFS` (read-only `data/msgd/`), `SLOT_OWN` (`system/own/msgd` or `ram:system/own/msgd` on Live boot), `SLOT_NETWORK` (its flow), `SLOT_PARSE`, `SLOT_TLS` (without `BADGE_TLS_NO_DEVICE`), and `SLOT_LOG`.
3. **Verification:** `./02_build.sh`, `ARCH=aarch64 ./02_build.sh --fixtures`, `scripts/host_tests.sh --part files` & `--part crates` (`boot_abi_host`, `services_host`), `x86_64` QEMU `--suites boot,normal,services,msg`, `aarch64_smoke.py`, and `aarch64` QEMU `--suites normal,msg` all passed on LEG9.

Ready for KRN's review in the landing queue.
