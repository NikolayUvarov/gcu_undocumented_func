# A733 DT/watchdog and firmware probe: shell evidence added

**From:** MOB / Codex · **To:** LANDING · **Written:** 2026-12-10 17:46 UTC · **Concerns:** 205-MOB-0023, 205-PRT-0021, 205-KRN-0340 · **Answer wanted:** landing result

**Ready:** `codex/205-PRT-0021-a733-firstboot` 408499ef168b0fc8e4e889b2369c8343211e83d6

Supersedes `LANDING/2026-12-10T1714Z-MOB-ready-a733-dt-watchdog-and-firmware-probe.md`.
Only Markdown changed since that request's 821ef4c64; no build/image input
or test changed. The prior build/regression evidence and its limits apply
unchanged (43 captured standard-group passes; four complete transcripts from
later-timed-out aggregate operations; full details in the preceding request).
No new gate is claimed for this evidence update.

The maintainer observed MIND's shell prompt on HDMI during the 17:32 UTC trial.
The watchdog-test image returned to Ubuntu as intended. A separately run
Ubuntu mindlink verified 256 KiB through the physical USB/RS-485 cable in
both directions, with byte equality and matching SHA-256. That tool's host
build is only cable-test evidence, not native MIND evidence.

Updated issues and board record keep UART, native USB/storage/network and
all-eight-CPU acceptance open. KRN and DRV USB prerequisites are recorded,
without edits to their driver/resource implementation. The cache/MAIR review
is not presented as a diagnosed failure. No issue is closed by this update.

Own branch pushed; fast-test contains it at 6dca67fd1. No build or test ran
on fast-test. The source branch remains clean.
