# 213-DRV-0131 — `usb_host`: a polled endpoint that failed is polled again for its next owner, so the cable's converter comes back

**Type:** driver (`usb_host`, xHCI) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 201; run on the Ryzen for 4 hours with no endpoint failing; left: a transaction error there, and the revival seen) · **Blocked by:** the Ryzen back on MIND Core (it has run Linux since 2026-12-03) · **Main task:** [213](213-amd-ryzen-pc.md), [800](800-mind-link.md) · **Constitution:** MC-6.1, MC-12.1

## Problem

The device sweep of the Ryzen on 2026-12-02 (boot 140, release 202612021004; `log:boot0140.log`):

- 1950.855 s: `[USB] XHCI 1: SLOT 5 ENDPOINT 5: INTERRUPT TRANSFER FAILED (COMPLETION 4)`. Slot 5 is the cable's
  converter, the CH340 `1A86:7523` on the hub's port 1.4; endpoint 5 is its bulk IN endpoint, which `usb_host` polls
  for `usb_serial` (usb.wit 1.3). Completion 4 is a transaction error.
- At that moment a USB speakerphone (`CAFE:4014`) was plugged into port 1.2 of the same hub (1951.367 s).
- `usb_serial` then logged `THE CONVERTER IS GONE (NotFound)`, released it, found it again a second later
  (`CH340 1A86:7523 (VERSION 0x31) AT 460800 BIT/S` — its control requests answered) and lost it again at the first
  read, every second from then on: 944 times each line in the 2048 records of the ring at 3213 s. The link's mark went
  `Unconnected` at 1954.6 s. The cable stayed dead, and the two lines a second pushed everything else out of the ring
  (it held the last 16 minutes).

**Why.** An xHCI controller halts an endpoint on a transaction error. `usb_host`'s `report()` marks the polled
endpoint `failed` and queues nothing more; `take_reports()` then answers `NotFound`; `release()` only drops the queued
reports (`forget`), and the next claim reads the same failed endpoint. Nothing resets it, so a transient error ends
the converter's line until it is unplugged or `usb_host` restarts. Keyboards, mice and the Bluetooth controller's
events are polled the same way.

## Plan

- `usb_host/src/revive.rs` (no kernel, host-tested): what a failed endpoint needs by its completion code (xHCI 1.2,
  4.6.8): after a transaction error its toggle is kept (Reset Endpoint with TSP, as Linux's soft retry); after a stall
  the toggle starts again and the device's halt is cleared (CLEAR_FEATURE ENDPOINT_HALT); otherwise the host's side
  alone. The Reset Endpoint command's control word. `said()`: an endpoint that fails each time it is polled again is
  logged the first three times, then at the 4th, 8th, 16th and on, so it cannot fill the log.
- `xhci.rs`: the polled endpoint keeps the code it failed with; `revive()`: Reset Endpoint, its dequeue past the
  transfers it left, ARMED transfers queued again, the failure cleared.
- `main.rs`: `release()`, `release_all()` and the xHCI `claim()` revive each failed polled endpoint of the interface for
  its next owner (the device's halt cleared after a stall), with one line:
  `[USB] XHCI n: SLOT s ENDPOINT d: POLLED AGAIN FOR ITS NEXT OWNER AFTER COMPLETION c (ITS TOGGLE KEPT), r TIMES SO FAR (213-DRV-0131)`;
  it and `INTERRUPT TRANSFER FAILED` follow `said()`.
  `usb_serial` releases a lost converter and claims it again a second later, so it reads again.
- A device that is really gone fails again, and its port's change removes it, as before.

## Acceptance criteria

- Host cases (`tests/usb_revive_host.rs`): each code's revival, the command's word and which failures are logged.
- On the Ryzen: after a transaction error on the converter's endpoint (a plug on the same hub), the revival line, then
  the converter's line once and the link connected again, with no second-by-second loop.

## Progress

**2026-12-02, on the branch:**
- The revival, as planned, for xHCI. `tests/usb_revive_host.rs`: 5 cases pass; `usb_host` builds for x86_64 and
  aarch64 without warnings; `02_build.sh` (x86) and all of `scripts/host_tests.sh` (with OpenSSH's server) exit 0 on
  LEG9.
- **Not shown:** the Ryzen. The xHCI commands themselves have no host model (EHCI and OHCI have); only the machine shows
  the endpoint polled again. A plug on the converter's hub made the error once; it may not come again at will.
- **Not done here:**
  - EHCI and OHCI keep their failed endpoints the same way (`ehci.rs`, `ohci.rs`).
  - `usb_hid` forgets a device whose reports fail without releasing it, so even on xHCI its interface is not claimed
    again until a replug. Releasing it there would loop on EHCI and OHCI until they revive too, so it waits for them.
  - `usb_serial`'s two lines a second while a converter cannot be claimed (LNK's file) could be said once.

**2026-12-02, on the Ryzen:** bench release 202612021426, boots 142 (55 min) and 143 (3 h 5 min) on slot B (`BUILD:
BRANCH HEAD, COMMIT 861a7cf73578`). The tree is `claude/213-DRV-0127-usb-c-displayport` 9f6cfefa6 with this branch at
6bbc85827 and 213-DRV-0129 and 0130 merged.
- **No polled endpoint failed in either boot.** No `INTERRUPT TRANSFER FAILED` or `POLLED AGAIN FOR ITS NEXT OWNER` line
  appeared.
- The cable's converter was found once at the start (`[SERIAL] CH340 1A86:7523 (VERSION 0x31) …`) and never lost.
- `usb_host`, `usb_serial` and `usb_hid` were each started once.
- So **the revival did not run** on the machine. Its criterion waits for a transaction error on the converter's endpoint
  (a plug on the same hub, as in boot 140). 213-DRV-0132 read the revival for what could stop a long boot and found
  nothing: it runs only when an interface is claimed or released, with deadlines and no loop.

**2026-12-03, with `main` 9324d1878 merged** (LEG9, `MIND_SSHD`, 4 CPUs): `scripts/ci_local.sh` passed these groups:
- "build (x86)";
- "host tests" (7197 passed, 0 failed);
- "build (x86 test programs)";
- "x86: services, storage, audio" (`usbaudio`, `usbload`, `link`);
- "x86: keys, shell, tools" (`usb`, `ehci`, `ohci`, `cameras`);
- "x86: the cable with no words";
- "x86: USB image".

These suites show the paths the change sits on still work. None of them checks for a failed endpoint polled again, so
the revival itself is shown by the host cases only.

**2026-12-09: in `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit 8925aa0c0), with the gate of that
round green.
- **Not shown:** the revival on the Ryzen. It needs a transaction error on the converter's endpoint, as a plug on the
  same hub made in boot 140, and that may not come at will.
- **What it waits for:** no MIND build has run on the Ryzen since 2026-12-03 17:17 UTC. It runs Linux for the
  maintainer's other project, and its MIND agent is offline. Once it runs a build from `main` again, a device plugged
  into the converter's hub (port 1.2, as the speakerphone was) is the way to try for the error. That plug needs someone
  at the machine.
- [213-DRV-0132](213-DRV-0132-the-bench-boots-end-at-1525-was-the-power-button.md), now in `main`, read the revival
  for what could stop a long boot and found nothing.

## Related

[800-LNK-0002](800-LNK-0002-usb-serial-ftdi-and-ch340.md) (`usb_serial`), [000-DRV-0101](000-DRV-0101-usb-host-starts-bulk-transfers-and-answers-from-its-loop.md),
[700-DRV-0047](../issues-done/700-DRV-0047-the-bluetooths-events-without-loss.done), [213](213-amd-ryzen-pc.md).
