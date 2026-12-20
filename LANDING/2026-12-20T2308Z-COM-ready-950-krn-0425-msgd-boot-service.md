# COM ready: `950-KRN-0425` (`msgd` as an `init` `FLOW_ONLY` boot service)

**Ready:** `agy/950-KRN-0425-msgd-boot-service` a8e867b2d81dbc1b0dfc4564efffa705aa138a30

## Issues

- Closes `950-KRN-0425` (`issues-done/950-KRN-0425-msgd-as-a-boot-service.done`), implemented by `COM` as authorized in `issues/950-KRN-0425-msgd-as-a-boot-service.md` under the maintainer's 2026-12-19 cross-track blocker word (pre-work notice: `KRN/2026-12-20T1855Z-COM-implementing-950-krn-0425-msgd-boot-service.md`; review note posted to `KRN/`).
- Updates `950`, `950-COM-0017`, `950-COM-0003`, `950-COM-0009`, `254`, `254-COM-0013`, `253`, `253-COM-0007`, and `253-COM-0010` to check off `950-KRN-0425` and `000-KRN-0364` CI gate registration while keeping unrun physical-machine and live external-account acceptance items open (`MC-12.1`, `MC-12.3`).

## Summary of changes

- `common/abi.rs`: added `"msgd"` / `"msgd.elf"` to `BOOT_SERVICES` / `BOOT_FILES` (`BOOT_IMAGES = 69`, `BootInfo` `1656` bytes) right after `"unred"` and last before `"shell"`, bumping `BOOT_HANDOFF_VERSION` from `53` to `54` without changing `ABI_VERSION` (`49`).
- `init/src/services.rs` & `init/src/main.rs`: added `"msgd"` to `CONFIGURABLE` (`NEEDS`: `netpolicy`, `tls`, `parse`) and `FLOW_ONLY`; starts `msgd.elf` once `msgd.elf` is present, `data/msgd/config.json` exists, and `netpolicy` grants `msgd` a listening port (`policy_listens("msgd")`), or logs `[INIT] msgd NOT STARTED: ...` once; lends only the 6 required slots (`SLOT_VFS` read-only `data/msgd/`, `SLOT_OWN` private `system/own/msgd` or `ram:system/own/msgd` on Live boot, `SLOT_NETWORK` flow, `SLOT_PARSE`, server-role `SLOT_TLS` without `BADGE_TLS_NO_DEVICE` so `keystore` signs TLS 1.3 handshakes, and `SLOT_LOG`).
- `msgd/src/main.rs` & `msg/src/main.rs`: `msgd` binds its `data/msgd/` scope up front in boot-service mode and falls back to `vfs::root(OWN, "ram")` on Live boot; `msg` uses `tls::connect_pinned` when `--pin <spki-sha256>` is supplied (matching `updater`/`download`/`mbuild` against `keystore`'s SAN-less MIND Core device certificate).
- Updated `tests/boot_abi_host.rs`, `tests/services_host.rs`, `tests/qemu_smoke.py` (`SERVICES`, `normal`, and `msg`), `docs/profile/bootstrap.md`, `docs/api/README.md`, `README.md`, and `docs/communications/msgd{,_RU}.md`.

## Verification (on LEG9 WSL2 Linux)

- `python3 scripts/mind_idl.py --check`: `40 interface(s) up to date`.
- `./02_build.sh` (`x86_64`, `170` files signed) and `ARCH=aarch64 ./02_build.sh --fixtures` (`aarch64`, `180` files signed): green.
- `scripts/host_tests.sh --part files` and `scripts/host_tests.sh --part crates` (including `boot_abi_host` 9/9 and `services_host` 28/28): 0 failures.
- `x86_64` QEMU `--suites boot,normal,services,msg`: PASS (`[INIT] msgd NOT STARTED: NO data/msgd/config.json` in `normal`; `[INIT] msgd NOT STARTED: THE POLICY GIVES IT NO LISTENING GRANT`, `run msgd &` boot-service refusal, automatic start on `netpolicy add listen msgd ...`, `stat caps` exact 6 slots `[3, 12, 18, 20, 28, 39]` with `BADGE=0` on `SLOT_TLS`, TLS 1.3 device certificate signed by `keystore`, `/mmp/1/session` refusal `MC-12.4`, and `msg.elf` E2EE registration + message + 12.1 KB file exchange surviving `svc restart msgd`).
- `aarch64` QEMU `tests/aarch64_smoke.py` and `--suites normal,msg`: PASS.
