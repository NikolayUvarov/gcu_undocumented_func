# Code audits and their assessments

This folder keeps the code audits of MIND Core and their assessments. The maintainer audits; an agent assesses each finding against the code.

## Latest board audit

- [2026-12-08 boards and Effector](2026-12-08-boards-effector-audit.md): fixed download/journal/polling issues, native rollback evidence, pending WLAN/tearing/heartbeat work.

## Files

- `YYYY-MM-DD-baseline.md`: the state of the repository before an audit (what is done, against the Constitution's stages), with the commits it describes.
- `YYYY-MM-DD-<scope>-audit.md`: an audit, with the commit it was made on.
- `YYYY-MM-DD-<scope>-validation.md` (older records use `.txt`): commands, per-suite outcomes and evidence limits for that audit.
- `repro/`: executable audit reproductions; their assertions establish the observed defect, not a successful fix.
- `YYYY-MM-DD-<scope>-assessment.md`: the assessment of that audit. For each finding:
  - its verdict against the code at the audited commit: confirmed, partly confirmed, or not confirmed;
  - its severity and the Constitution clauses it touches (`MC-…`);
  - the track that owns the code;
  - the issue that already covers it, if one exists.

  Then the audit as a whole: what it covers and what it leaves out.

## From a finding to work

A confirmed finding becomes work in its track, as [AGENTS.md](../AGENTS.md) says:

- a task in `issues/` for a track the assessing agent may work in;
- otherwise a request in `issues/requests-<TRK>.md`.

The assessment links each finding to that issue or request. A vulnerability goes the way [SECURITY.md](../SECURITY.md) says, not into this folder.

An audit's results are evidence of what was reviewed at that commit, not a proof (MC-12.2).

## Contents

| File | What |
|---|---|
| [2026-12-14-ryzen-hardware-audit.md](2026-12-14-ryzen-hardware-audit.md) | Ryzen 9 5900HX boots 149–153, USB-C replug, capture and reboot fixes, slot A update, first ping, persistent Wi-Fi delays, Effector485, wake delays, display, disk mapping, TPM, audio and Linux Radeon compute results |
| [2026-12-11-board-task-status-audit.md](2026-12-11-board-task-status-audit.md) | H5/Zero 3 landed-code and board-evidence reconciliation; stale blockers removed, remaining hardware criteria preserved |
| [2026-12-09-orangepi4pro-nvme-boot-prep.md](2026-12-09-orangepi4pro-nvme-boot-prep.md) | A733 NVMe GPT, verified Ubuntu clone and reserved MIND half; SD-loader/NVMe-root boot and next-restart SD return verified on 2026-12-10 |
| [2026-12-09-orangepi4pro-a733-audit.md](2026-12-09-orangepi4pro-a733-audit.md) | A733 live hardware inventory, UEFI/layout and DT blockers, Ubuntu NPU execution baseline, native support limits and owner requests |
| [2026-12-08-h5-audio-listening-audit.md](2026-12-08-h5-audio-listening-audit.md) | H5 microphone heard continuously; beep chunk padding reproduced; reversed speaker channels await a controlled routing check |
| [2026-12-08-h5-display-restart-audit.md](2026-12-08-h5-display-restart-audit.md) | H5 display replacement refuses an unrecognized active buffer; recovered by the original boot, KRN lifecycle request |
| [2026-10-16-astra-x86-targeted.md](../docs/validation/2026-10-16-astra-x86-targeted.md) | Frozen c493 source: nine targeted host/TLC/x86 groups pass; retained failures, exact configurations and full-gate/physical limits |
| [2026-10-16-hardware-test-readiness.md](2026-10-16-hardware-test-readiness.md) | Intel MacBook/Ryzen implementation boundaries, owner requests and separate physical acceptance |
| [2026-10-16-rtl8168-deadline-audit.md](2026-10-16-rtl8168-deadline-audit.md) | RTL8168 per-read/global/PHY deadline correction and exact host evidence |
| [2026-10-16-xtal-cleanup-audit.md](2026-10-16-xtal-cleanup-audit.md) | Shared XTAL helpers could overwrite an unfinished command during board cleanup; bounded preflight correction and regression scope |
| [2026-10-16-network-validation.md](2026-10-16-network-validation.md) | Later ABI/Realtek validation subsets, retained TLS-fixture failure, MacBook/Ryzen hardware acceptance still open |
| [2026-10-15-astra-validation.md](2026-10-15-astra-validation.md) | Exact ASTRA candidate, 24 passing host/x86 groups, deferred ARM and hardware limits |
| [2026-10-15-hardware-audit.md](2026-10-15-hardware-audit.md) | Ryzen cache and NIC findings, bounded network work, UI reports, Effector prerequisites, task routing and separate hardware acceptance |
| [2026-10-16-download-recheck-stall.md](2026-10-16-download-recheck-stall.md) | Intel 6 GiB gate stalls on the already-complete download recheck; exact failure, uncertain cause and NET investigation request |
| [2026-10-16-bcm-tx-wait-audit.md](2026-10-16-bcm-tx-wait-audit.md) | BCM4331 TX status loop bypasses its deadline on intermediate/unrelated statuses; owner request and hardware evidence boundary |
| [2026-10-09-baseline.md](2026-10-09-baseline.md) | The state of the repository before the first audit |
| [2026-10-09-repository-audit.md](2026-10-09-repository-audit.md) | Code audit at `2cbda21`: eight confirmed findings covering FAT, blockstore, packaging, CI and file-manager/editor data loss; routing and acceptance criteria |
| [2026-10-09-validation.txt](2026-10-09-validation.txt) | Host-test results, skipped checks, existing ELF fixture hashes and audit reproduction output |
| [repro/README.md](repro/README.md) | Commands for ten reproducible checks of the eight findings |
| [2026-10-09-repository-assessment.md](2026-10-09-repository-assessment.md) | Assessment of that audit at `75bbfcf`: all eight findings confirmed against the code; priorities revised for A03, A05 and A07; owners and what the audit leaves out |
