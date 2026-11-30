# Landing request: 100004-MOB-0015 — the H5's Wi-Fi chip up on the board (three host fixes; phase 1 seen)

**From:** MOB (the MOB owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-MOB-0015-h5-wifi-board` 3dcce5535

**What it changes:**
- **7357aaf70, `sunxi_mmc/src/host.rs`: a write's first word is held in the FIFO before the command.**
  - The problem: at mmc1's slow module clock, the FIFO's reset ends inside the controller after its GCTRL bit already reads clear. The next word written is dropped, the controller keeps asking for data, and the card stays in TRN.
  - The fix: the first word goes in before the command, and is written again until the FIFO holds it, within RESET_NS.
  - `sunxi_mmc` (the boot card) uses the same file.
- **0617c36f4, `sunxi_mmc/src/sdio.rs`: the first CMD5 after RES is asked again while unanswered, within 50 ms.**
  - The card never answers the first CMD5 after RES and CMD0; it answers the second, 1 ms later.
  - An empty slot still fails in under 100 ms.
- **8ae96644e, `sdio.rs`, `bcm_fmac/src/chip.rs` and `host.rs`: the card clock is timed, not assumed to be 24 MHz.**
  - U-Boot leaves mmc1 at about 200 kHz undivided: 199 854 Hz, timed by CMD0's 80 clocks. So the old dividers gave 1.5 kHz to identify and 100 kHz after.
  - The dividers are now the smallest that keep the card at 400 kHz or less to identify and 25 MHz or less after.
  - The SDIO CARD line now names the clock.
- **3dcce5535, text only:** the issue's board run; the Zero Plus2's profile rows (Network, Wi-Fi power, Storage) and `evidence.md`.
- **Model checks:** each fails without its fix.
  - `tests/sunxi_sdio_host.rs` (20): a late FIFO reset; a module clock other than 24 MHz; a card deaf just after RES; command time in card clocks.
  - `tests/bcm_fmac_host.rs` (24): the whole bring-up on mmc1 as the board has it, and again after a restart.

**Why:** on the first board run (`fast-test` afb3a8e54), the bring-up stopped at the first CMD53 write.

**It advances:** 100004-MOB-0015. Phase 1 is seen on the H5, with this branch's `bcm_fmac` replaced over the link on a `fast-test` afb3a8e54 card:
```
SDIO CARD: MANFID 0x02d0:0xa9a6, … 4 DATA LINES; CARD CLOCK 199854 HZ UNDIVIDED (TIMED), DIVIDERS 0 TO IDENTIFY, 0 AFTER
FIRMWARE: 419798 BYTES INTO RAM AT 0, READ BACK THE SAME
NVRAM: 500 BYTES INTO RAM AT 0x7fe0c, READ BACK THE SAME
FUNCTION 2 READY: THE FIRMWARE RUNS
UP IN 11061 MS
FIRMWARE'S VERSION ("ver"): wl0: Mar 30 2021 01:12:21 version 7.45.98.118 (7d96287 CY) FWID 01-32059766
MAC ADDRESS ("cur_etheraddr"): b0:f1:ec:60:6e:a0
```
It then polled for 43 min with no failure.

Not shown on the board:
- a cold start: each run came after the card's old driver had run in the same boot;
- the boot card's writes through the changed `host.rs`: host tests only.

**Tested on LEG9:**
- the host tests `sunxi_sdio_host` 20/20, `bcm_fmac_host` 24/24 and `sunxi_mmc_host` 24/24;
- `bash ./02_build.sh`;
- all of `scripts/host_tests.sh` with `MIND_SSHD`, exit 0;
- `ci_local` groups "build (aarch64)" and "aarch64: programs, shell and four CPUs": PASS. The second group first failed at QEMU's QMP socket path, over 108 bytes under the scratchpad's TMPDIR, and passed with a short TMPDIR.

In `fast-test` (9ec691a06).
