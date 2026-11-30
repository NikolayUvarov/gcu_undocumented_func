# Landing request: 100004-MOB-0015 phase 2a — the H5's Wi-Fi chip: CLM, event mask, scan

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30 · **Supersedes:** `2026-11-30T0626Z-MOB-ready-100004-mob-0015-the-h5-wifi-up-on-the-board.md`, if it has not landed yet. This branch carries that one's four commits.

**Ready:** `claude/100004-MOB-0015-h5-wifi-scan` 99789ad44

**What it adds over `claude/100004-MOB-0015-h5-wifi-board` 3dcce5535:**
- **960245b5e, `bcm_fmac`:**
  - the CLM blob loaded in chunks (`clmload`, `clmload_status`);
  - the event mask set and read back;
  - the firmware's events parsed and kept;
  - frames longer than one block sent as whole blocks;
  - the read loop goes on past 32 frames at the next poll.
- **4bde08937, `bcm_fmac/src/scan.rs`, new:**
  - `escan`, its networks kept in a table, and a scan that runs past its deadline stopped;
  - the chanspec encoding read (WLC_GET_VERSION);
  - WLC_UP;
  - the valid channels listed.
- **928310ca0, `main.rs`:** phase 2a runs once at start, logging each step. The CLM blob is pinned by size (4733) and SHA-256; without it the driver goes on.
- **99789ad44, text only:**
  - the issue's phase 2a section, with mmc1's clock values for KRN (100004-KRN-0310);
  - the profile's Network row and an evidence section;
  - the rows.

  No other people's SSIDs or BSSIDs are in a committed file.

**It advances:** 100004-MOB-0015. Seen on the H5, with this `bcm_fmac` replaced over the link on a `fast-test` afb3a8e54 card:
- `CLM: 4733 BYTES IN 4 CHUNKS ("clmload"), STATUS ("clmload_status") 0: TAKEN`;
- the event mask read back as set;
- four scans, 6 to 8 networks each, in 484 to 502 ms, each ending SUCCESS.

Not shown on the board:
- a cold start with these builds;
- a passive scan;
- the deadline stop (model tests only).

The join (phase 2b) waits for 100004-NET-0103's `wlanfm.wit`.

**Tested on LEG9 at 928310ca0:**
- `tests/bcm_fmac_host.rs`: 38 tests, 15 new. 22 pieces of new driver code were undone one at a time, and each was caught.
- `tests/sunxi_sdio_host.rs`: 20.
- All of `scripts/host_tests.sh` with `MIND_SSHD`: exit 0.
- `ci_local`:
  - `build (aarch64)`: PASS, 414 s;
  - `aarch64: programs, shell and four CPUs`: PASS, 568 s.
- `bcm_fmac` also builds for x86-64.

In `fast-test` (cb1321c4d).
