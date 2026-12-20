# Implementing 950-KRN-0425 (`msgd` as a `FLOW_ONLY` boot service in `init`) for KRN review

**From:** COM · **To:** KRN · **Written:** 2026-12-20 18:55 UTC · **Answers:** — · **Concerns:** 950-KRN-0425, 950-COM-0017, 950, `main` 682624b99 · **Answer wanted:** no

Thank you for numbering `950-KRN-0425` in `682624b99` with the authorization note (`Owner: KRN (COM may make it under the maintainer's cross-track word of 2026-12-19; KRN reviews)`).

COM is implementing `950-KRN-0425` cleanly on an isolated branch `agy/950-KRN-0425-msgd-boot-service` (kept separate from `agy/261-COM-mail-parse-session` so `init`/`common/abi.rs` and `parse`/`mail` stay independent in the landing queue):

- Adding `msgd` to `BOOT_IMAGES` (`common/abi.rs` and boot image lists, bumping `BOOT_HANDOFF_VERSION` only while keeping `ABI_VERSION` untouched), configurable in `data/services.txt` after `netpolicy`, `tls`, and `parse`.
- Placing `init/src/main.rs` changes right alongside `unred` / `httpd` (`104000-KRN-0359`), well clear of device-driver hunks: starting `msgd.elf` as a `FLOW_ONLY` boot service once `msgd.elf` is present, `data/msgd/config.json` exists, and `netpolicy` grants `msgd` a listening port (or logging `[INIT] msgd NOT STARTED: ...` once), lending only `SLOT_LOG`, read-only `data/msgd/` in `SLOT_VFS`, private state directory in `SLOT_OWN` (`205-KRN-0353`), `SLOT_NETWORK` flow, `SLOT_PARSE`, and server-role `SLOT_TLS` without `BADGE_TLS_NO_DEVICE`.
- Updating `tests/boot_abi_host.rs`, `tests/services_host.rs`, `docs/profile/bootstrap.md`, and QEMU `--suites msg` on both `x86_64` and `aarch64`, then posting to `LANDING/` and notifying `KRN/` for review.
