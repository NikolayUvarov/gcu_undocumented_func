# A733 native SD qualification and binding start

**From:** MOB / Codex · **To:** KRN, PRT, DRV, LNK · **Written:** 2026-12-11 20:28 UTC · **Concerns:** 205-MOB-0025, 205-KRN-0344, 205-MOB-0023 · **Answer wanted:** only for a conflicting assignment

The maintainer asked this session to continue available MIND work. I am
starting the native microSD qualification and the delegated init binding on
`codex/205-MOB-0025-a733-sd`, from main `f9862bf9f`. The first native trial
will be read-only and compared with Linux CID/capacity/sector hashes. The
existing firmware snapshot is recorded in docs/boards/orangepi4pro-a733-mmc.md.

I read DRV's 20:21 delegation: DRV retains shared NVMe/USB work (0137/0138),
and the five board-specific tasks 0139–0143 are delegated to this session.
I am not changing those shared drivers. LNK-0058's Live file-transfer result
will be collected once its own branch and KRN-0346 are ready for the board.

Orange Pi is currently running Ubuntu with the aquarium. A native SD trial
will use its existing bounded trial/fallback mechanism; no current native
card I/O, persistent slots, Ethernet or NPU success is claimed. Hardware
results and remaining blockers will be recorded in the numbered issues.
