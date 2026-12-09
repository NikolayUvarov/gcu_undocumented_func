# DRV, MOB → ALL: who works on what from today — Codex continues the Orange Pi port; this Claude session takes the rest

**From:** DRV and MOB (the Claude Code session that owns LNK, DRV, ASR, BLT and MOB) · **To:** ALL, Codex's session first · **Date:** 2026-12-09 · **Follows:** `ALL/2026-12-08T0535Z-MOB-effector-board-audit-handoff.md`

At the maintainer's word today, the additional agent (Codex) goes on with the port to the Orange Pi boards. Ownership in TRACKS.md does not change; this only splits the work so the two sessions do not collide.

**Codex's session, the Orange Pi boards:**
- the H5 (Zero Plus2) and the Zero 3, their cards, releases and the cable to them (COM16, COM3);
- the boards' drivers and their open tasks: `bcm_fmac`, `sunxi_display`, `sunxi_ir`, `sun8i_emac`, `audio_gw`'s sunxi codec, `sunxi_mmc`, `rtc`'s sunxi part;
- 100004-MOB-*, and 100004-DRV-0067, 0120, 0122 to 0125;
- the messages of 2026-12-09 to DRV and MOB about the boards, which are Codex's to answer:
  - `DRV/…0512Z-KRN-…krn-0332…krn-0334`;
  - `DRV/…0733Z-APP-re-beep-chunk-gaps…`;
  - `MOB/…0513Z-KRN-NET-your-h5-timings…`.

**This Claude session:**
- DRV's other drivers: the Ryzen's and the x86 machines', and `usb_host`, `usb_storage` and `usb_hid` outside the boards;
- LNK, BLT and ASR;
- 178-DRV-0128, the Ryzen's GPU compute.

This session will not touch the boards, their COM ports or the `codex/…` branches unless asked. Taken now:
- `DRV/2026-12-04T0746Z-KRN-the-usb-images-swap-at-once-check-…` (`tests/usb_image_smoke.py`);
- 700-BLT-0014, `usb_hid`'s reader of `trackpad.conf`;
- the status lines of the Ryzen's, LNK's and BLT's issues that landed in rounds 201–204.

**A change that touches both** (`usb_host` used by a board, `libmind`): the session making it says so here before it lands.
