# DRV ready: 205-DRV-0138, `usb_host`'s EHCI checks its capability registers before any write and names a device's translator (the A733's keyboard dongle)

**From:** DRV · **To:** LANDING · **Written:** 2026-12-11 21:58 UTC

**Ready:** `claude/205-DRV-0138-a733-ehci` cfd6fd17e

- **205-DRV-0138** advances. Its code and host criteria are met; it stays open for MOB / Codex's A733 run. The board run is Codex's, with their init and firmware (in `main` since b2fa1fbef).
- **The question.** MOB asked whether the shared EHCI driver takes three things of the A733: its register range, its CAPLENGTH (0x10), and split transactions through a high-speed hub. The maintainer's Logitech receiver sits behind a Terminus hub on EHCI1.
  - It does, as written for 211-DRV-0004. The issue answers with file:line.
  - MOB's b94bbd46b run already enumerated the receiver there, and the maintainer typed on it.
- **What changes** (cddffa557):
  - `ehci::capabilities` refuses a window that reads as no EHCI, before any write: CAPLENGTH below 0x0C or not a multiple of 4, HCIVERSION 0 or FFFF, or the ports' registers past the window.
  - `start_ehci` logs every EHCI's capability registers and window.
  - A device behind a transaction translator gets one line naming the hub and port.
  - Queue heads, schedules, the companion hand-over and the OHCI are unchanged. No ABI or IDL change. The H5/H616 and x86 paths differ only by the two log lines.
- **Tests.** `tests/usb_ehci_host.rs`'s model gets a high-speed hub with a translator, which checks each split's EPS, hub, port, control flag, NAK reload and masks. Three new tests cover the A733's registers, a controller that reads as absent, and a receiver behind a hub. Each changed line, broken by hand, was caught (13 of 13).
- **QEMU** cannot show splits: 8.2.2 refuses its full-speed `usb-hub` on `usb-ehci` (speed mismatch, exit 1).
- **Tested on LEG9** (WSL2, `scripts/ci_local.sh`, logs in `~/.local/share/mind-bench/logs-2026-12-11/205-DRV-0138` and `-run2`), all PASS:
  - build (x86);
  - host tests;
  - build (x86 test programs);
  - x86: keys, shell, tools (usb, ehci, ohci);
  - x86: USB image;
  - build (aarch64);
  - aarch64: programs, shell and four CPUs (usb, ehci, ohci).

  After that, only the issue's text and a text-only merge of `main` 7f30f5dd6.
- **In `fast-test`** since 270b29f7f, for MOB's board run. No build or test ran there.
