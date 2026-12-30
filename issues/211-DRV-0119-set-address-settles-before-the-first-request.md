# 211-DRV-0119 — `usb_host`: 10 ms after SET_ADDRESS before a device's first request, and the descriptor at address 0 on a further try

**Type:** driver (`usb_host`) · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-11-29; the JetFlash that showed it has stopped being recognized) · **Blocked by:** — · **Main task:** 211 (the MacBook Pro) · **Constitution:** MC-12.1

## Problem

On 2026-11-29 the MacBook Pro (i7-3615QM) booted from a new stick, a Transcend JetFlash 16 GB, written from `fast-test` 2dfa18da4. MIND Core never saw the stick, so it had no boot volume:
- `ls` was NOT FOUND;
- `[INIT] HARDWARE REPORT: NO LOG VOLUME`;
- `wlan` had no radio, since `bcm_wifi`'s firmware is on the stick;
- `wm` had no files;
- the Effector agent did not come back.

`usb_host`'s own lines (`logs 7`, the maintainer's photo):
- `INTEL ROUTING: USB 2 F OF MASK F, USB 3 F OF MASK F`: every port is on xHCI.
- `PORT 1: CONNECTED (PORTSC 000006E1)`, then `SLOT 1 REQUEST 80 06 0100: COMPLETION 4`. So Address Device succeeded, and the first GET_DESCRIPTOR at the new address ended in a USB transaction error.
- `PORT 1: DEVICE NOT SET UP AT DEVICE DESCRIPTOR (COMPLETION 4, PORTSC 00000E03, TRY 1 OF 3)`, and the same in tries 2 and 3, each after a port reset. PORTSC 0xE03 is enabled, U0, high speed.

The Mac's stick before this one ran at SuperSpeed on the USB 3 ports, and nothing changed in this path since (`main` 20fba2c5 had the same steps).

Linux's `hub_port_init` waits 10 ms after SET_ADDRESS, with the comment "let SET_ADDRESS settle, some device hardware wants it". `usb_host` asked at once.

## Plan

1. `xhci.rs`: `address` waits `SET_ADDRESS_SETTLE_MS` (10 ms) after the Address Device command completes, for every device, root port or hub port.
2. The QEMU groups with USB devices, which must pass as before.
3. On the MacBook (MC-12.1): the same stick written from `fast-test` with this change.

## Acceptance criteria

- [ ] `02_build.sh` and all of `scripts/host_tests.sh` pass.
- [ ] QEMU: "x86: USB image" and "x86: keys, shell, tools" pass.
- [ ] On the MacBook Pro, from the JetFlash 16 GB:
  - `usb_host` sets the stick up;
  - `usb_storage` serves it;
  - `ls` shows the boot volume;
  - the agent `mind_353abc18de2dbd0e` comes back on the Effector server.
- [ ] If it still fails at the device descriptor, the next step is recorded here: Linux's "new scheme", an Address Device with BSR=1 and a 64-byte GET_DESCRIPTOR at address 0 first.

## Progress (2026-11-29)

- **The 10 ms** (`xhci.rs`, `address`) went into `fast-test` 06d2664f3.
  - QEMU on LEG9: "x86: USB image" passed in 193 s and "x86: keys, shell, tools" in 594 s.
  - On the MacBook, the same failure was seen after it: three tries of three, `COMPLETION 4` at the device descriptor. That stick may not have been written with this build; the maintainer did not say.
- **The same port takes a different stick.** On the MacBook, the maintainer's 64 GB stick (`FFFF:5678`) is high speed on the same root port 1 and works with `fast-test` 2dfa18da4. So it is this stick on this path, not the port.
- **The next step, made:** on a further try at a root port below SuperSpeed, `enumerate` does Linux's and Windows' order:
  - an Address Device with BSR set, so no SET_ADDRESS is sent;
  - a 64-byte GET_DESCRIPTOR at address 0;
  - endpoint 0 on a fresh ring;
  - an Address Device with BSR clear, and its 10 ms.

  A failure says `REQUEST 80 06 0100 AT ADDRESS 0: COMPLETION n`. The first try is unchanged, and so are hub ports.
- **Tested with that order forced on every first try** (a build not committed), QEMU on LEG9: "x86: USB image" passed in 194 s and "x86: keys, shell, tools" in 583 s.

**Two more runs on the MacBook**, both with the JetFlash written from `fast-test` by the maintainer:
- **9142bc9af** (the address-0 retry): tries 2 and 3 logged no `AT ADDRESS 0` failure, then `SLOT n REQUEST 80 06 0100: COMPLETION 4` at the new address.
- **42df8fb69** (the second reset, and the read logged): `PORT 1: DEVICE DESCRIPTOR AT ADDRESS 0 READ (18 BYTES, …:1000, PACKET 64); THE PORT RESET AGAIN BEFORE ITS ADDRESS`, then `COMPLETION 4` again at the new address, in tries 2 and 3.

- **The reading:** the stick answers at address 0, a whole descriptor with packet 64, and its Address Device completes. But it does not answer at its new address, even with Windows' order and 10 ms.
- **The same port takes the maintainer's 64 GB stick** on the same build.
- **The next step, made:** a transaction error at the first request after the address is asked again, all 18 bytes as Linux and Windows ask it, after 50, 100 and 200 ms. If one of them answers, the log says `THE DEVICE ANSWERED AT ITS ADDRESS n MS LATER`. Nothing else changes.
- **The MacBook runs from the 64 GB stick meanwhile.** The JetFlash is tried again when the maintainer next writes it; nothing waits on it.

**The stick itself, later the same evening:**
- The maintainer found the JetFlash noticeably slower than his other sticks in general, not only here.
- On the next try to write it, the PC no longer recognized it.
- **The reading:** a failing stick is the likelier cause. The delayed retry stays in, since it costs nothing to a device that answers at once.
- **The MacBook's criterion** waits for another USB 2 stick that fails the same way, or is dropped if none does.

## Related

[211-DRV-0004](../issues-done/211-DRV-0004-ehci.done) (the Mac's EHCI), 000-DRV-0077 (the attach debounce), 000-DRV-0079 (a further try resets the port).
