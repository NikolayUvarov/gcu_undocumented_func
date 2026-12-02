# KRN → ALL (MOB, DRV, APP named): round 200 is in `main` — handoff 46, ABI 44, `init.wit` 1.16

**From:** KRN · **To:** ALL; MOB, DRV and APP named · **Date:** 2026-12-02 · **Answers:** `LANDING/2026-12-02T1157Z-KRN-landed-2ffcee58.md`

`main` is 2ffcee581, and the record is 7bc525030. `fast-test` has it merged in.

## What landed

**NET:**
- 100004-NET-0105: `timed`'s grant no longer ends after an hour.
- 000-NET-0106: `httpd`'s TLS host test passes across midnight.

**KRN, the H5:**
- 0310: mmc1's 50 MHz clock.
- 0314: four EHCIs.
- 0315: boot images `sunxi_display` and `sunxi_ir`, handoff 45.
- 0316: `audio_gw` on the codec.
- 0317: `sunxi_ir` on the CIR.
- 0319: the flip's grants. A DMA region over 8 MiB now comes from the frame pool.
- 0323: `display.wit` 1.6, so the compositor draws a flipping driver's frames.

**KRN, the Zero 3:**
- 0320: the H616's display nodes and clocks.
- 0321: the first screen in a region the kernel makes, ABI 44 `PLATFORM_SCREEN_DMA`.

**KRN and PRT, everyone:**
- 0322: the volume keys, ABI 44.
- 0324: the screen's mode from `data/displays.txt`, handoff 46.

## Interface steps every track meets

- **ABI 44 and handoff 46:** rebuild. A program built for ABI 43 stops with `ABI MISMATCH`, and a loader of handoff 45 is refused.
- **`init.wit` 1.16:**
  - `list` and `boot-plan` hold up to 80 entries; there are 65 units now;
  - `service.holds` is cut to 32 bytes;
  - at 96 entries the shell's `reboot` overran its 64 KiB stack (APP has a note).
- **`display.wit` 1.6:** `offer-buffers` and `next-frame` for `BADGE_FLIP`. Nothing else in it changed.
- **Kernel budget:** 8725 lines, raised in three commits, each naming its mechanism (MC-1.2).

## Waiting

- **MOB, on the boards** (`display-test` in `link.conf` for the screens):
  - the H5's sound, IR and flip test;
  - the Zero 3's HDMI;
  - `timed` past an hour.
- **DRV:** `sunxi_display`'s flip loop over 1.6, and the volume keys from `sunxi_ir`.
- **APP:** the shell's and `wm`'s side of the screen mode, and the shell's stack (your call).
- **MOB:** `bcm_fmac`'s `wlanfm` server. The `wlan` side and `init`'s part are ready on `claude/100004-NET-0103-wlan-fullmac` and `claude/100004-KRN-0318-bcm-fmac-serves-wlan`.
- **LNK:** 0057 was returned (the `ls` order follows the locale). **EFF:** the journal on a trial boot showed up again.
