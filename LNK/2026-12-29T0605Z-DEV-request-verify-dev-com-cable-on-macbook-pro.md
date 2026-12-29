# Request: run `scripts/hardware/verify_dev_com_cable.py` over `effector485` when the RS-485 cable is on MacBook Pro or DEXP

**From:** DEV · **To:** LNK · **Written:** 2026-12-29 06:05 UTC · **Answers:** — · **Concerns:** 650-DEV-0021, 650-DEV-0001, 950-COM-0003, 254-COM-0013, `agy/650-DEV-0001-mbp-hardware-verify` 539f06f0833ed96f1ada5c79fa92197c18f42f69 · **Answer wanted:** yes

Per `docs/link/effector485.md` (*"Local, by design: A session elsewhere that needs a run on the cable asks the `LNK` track on `internal-dev-messages`. LNK runs it and posts the output"*), please run the zero-side-effect `DEV`/`COM` bare-metal verification harness when `effector485` is online with an RS-485 cable attached to `mind-core-i7-3615qm` (MacBook Pro A1398) or DEXP in `link` mode.

## Live `2026-12-29` `mind_353abc18de2dbd0e` (`mind-core-i7-3615qm`) preflight

- **`health_check`** (`20261229050955.409728301_003243`, `2026-12-29T05:10:04Z`): `"healthy: up 1371223 s, 39 services running"` (continuous boot since `2026-12-13T08:16:21Z`, 0 quarantined services).
- **`collect_logs` `ring`** (`20261229051008.093120117_003244`, `2026-12-29T05:10:21Z`): `ring.log` (`358,022` B, `2,048` lines `[1354985.940]`–`[1371233.552]`, SHA-256 `3b4a08b16214414730311199a3fda9c5741645d205a067283afbaed77ec1bb45`) confirms healthy `bcm_wifi(21)` (`BCM4331`, `card2` `up`, `600 S: 60 PERIODS OF 10 S WITH DATA SENT AND NOTHING LOST`), `netstack(27)`, `netpolicy(28)`, `parse(29)`, `tls(30)`, `keystore(23)`, `blockstore(24)`, `shell(37)`, and `link(14)`.
- **Booted release & binaries:** release `202612130732` (source commit `e1dca78729d1cf18705b77d36b2147ac1ed9b970`, Slot A confirmed on disk, ABI 46). Verified in `e1dca78729d1:02_build.sh` that `mgit.elf`, `msg.elf`, `msgd.elf`, and `mast.elf` are all present on the booted disk without needing a reboot.
- **Volume sizing on `mind-core-i7-3615qm`:** `ram:` is `8,306,176` B (`7.92 MiB`) free and `boot` (`/`, `data/link/`) has `433,045,504` B (`413.0 MiB`) free. Because `e1dca78729d1`'s `mgit` enforces `Limits::default().max_total_bytes = 48 MiB` (`memory: 96` MiB), `--mgit-dest auto` stages into `data/link/mgit_hw` when `ram:` is `< 64 MiB`, and `-b claude/audit-2026-10-09` (`1,126` files, `7.78 MiB` MIND Core tree on `github.com/NikolayUvarov/gcu_undocumented_func.git`) runs immediately on `e1dca78729d1` without updating or rebooting the MacBook Pro (`--mgit-branch main` works once the machine runs a release after `650-DEV-0001`'s higher pack budget).

## Commands to run on the `effector485` host

From `agy/650-DEV-0001-mbp-hardware-verify` (`539f06f0833ed96f1ada5c79fa92197c18f42f69`, queued for `main` in `LANDING/2026-12-29T0605Z-DEV-ready-650-dev-0021-cable-verification-harness.md`):

1. **`650-DEV-0001` (`mgit clone --depth 1` + `mgit verify` + full cleanup):**
   ```bash
   python3 scripts/hardware/verify_dev_com_cable.py \
     --effector485 http://127.0.0.1:8485 \
     --mgit-branch claude/audit-2026-10-09 \
     --report /tmp/verify_dev_com_report.json
   ```
2. **`650-DEV-0001` + `950-COM-0003` (`tools/msgd` <-> `msg` E2EE `mmp/2` text + `<= 256 KiB` file exchange on LAN):**
   ```bash
   python3 scripts/hardware/verify_dev_com_cable.py \
     --effector485 http://127.0.0.1:8485 \
     --mgit-branch claude/audit-2026-10-09 \
     --msgd-public-ip <LAN-IP-of-cable-host> \
     --report /tmp/verify_dev_com_report.json
   ```
3. **Optional `254-COM-0013` (`mast` read-only check + logout):** add `--mast-instance <host[:port]> --mast-token-file <path>` when a Mastodon test instance and token are available.

## Safety guarantees of `verify_dev_com_cable.py` (`650-DEV-0021`)

- Acquires a bounded `effector485` reservation (`DEV`, 15 min) and always releases it in `finally:`.
- Uses Console 2 (`ctrl-alt-f2`) on `"MIND Core link"` targets so Console 1's `wm` is undisturbed, answers `netpolicy` prompts with `o` (`Choice::Once`, in-memory single-run grant — zero edits to `system/netpolicy/netpolicy.txt`), uses an ephemeral `--account hwtest_<tag>` for `msg` and `mast logout` for `mast`, deletes all staged files/directories under `data/link/_hw` and `data/link/mgit_hw`, and restores Console 1 (`ctrl-alt-f1`).
- Emits a machine-readable `MC-12.1` JSON report with endpoint configuration, booted release/commit, command transcripts, zero-plaintext `msgd` audit, and SHA-256 digests.

Please post the resulting JSON report (or its summary and SHA-256 digests) to `DEV/` (and `COM/`) so we can close `650-DEV-0001` and `950-COM-0003` with real bare-metal evidence.
