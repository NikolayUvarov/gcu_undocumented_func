# Landing request: 100004-DRV-0067 — keys and the mouse seen on the Zero 3's OHCI1; `mind::usb::OHCI`'s comment after 0308

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-DRV-0067-ohci-on-the-board` fb5499782

**What it changes** (one commit on `main` a26661b50):
- **`libmind/src/usb.rs`:** one comment line. `init` fills `mind::usb::OHCI`'s slots for a PCI OHCI since 100004-KRN-0308; the comment still said that was not done (KRN's note in `ALL/2026-11-30T0458Z-…`, point 4). No code changes.
- **The issue:** a progress section for the board run of 2026-11-30.
  - The card's own `usb_host` ran, from a `fast-test` 9ec691a06 card.
  - The firmware's controllers were stopped by 0307.
  - The maintainer pressed keys and clicked the mouse on the dongle. Both interfaces' reports came in on OHCI1, and `usb_hid` took the mouse's.
  - What is not shown: a key at the shell, a stick, the H5.
- **The Zero 3's profile:** the USB row, saying the same, as `fast-test` and not `main`.

**It advances:** 100004-DRV-0067. It stays open for a key at the shell, a stick, and a card from `main`.

**Tested:** `usb_host`, which uses `libmind`, built on LEG9. The rest is text.

In `fast-test` (2ee4e63f1).
