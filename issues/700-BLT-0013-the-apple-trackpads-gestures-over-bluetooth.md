# 700-BLT-0013 — The Apple trackpad over Bluetooth: a right click with two fingers, scrolling with three, as on the MacBook

**Type:** library (`bt_host`, `libmind::hid`) and driver (`bt_hci`) · **Owner:** `BLT` · **Priority:** P1 · **Status:** in progress (host cases pass; the QEMU groups and the run on the Ryzen are left) · **Blocked by:** — · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-12.1, MC-12.3

## Problem

[700-BLT-0008](../issues-done/700-BLT-0008-classic-hid-host.done)'s classic HID host sets the boot protocol on every
device. On the Ryzen (2026-11-28) the maintainer's Apple trackpad paired that way:
- BR/EDR 70:CD:60:FC:92:AF, class 002594, paired with no PIN typed, link key of type 0;
- its first report after `READY` was `[60, 01]`, then boot mouse reports such as `[00, 0B, 00]`;
- it moved the pointer and its press was a left click.

But two fingers never made a right click, and nothing scrolled: a boot mouse has one button for the pad and no
fingers. The MacBook's own trackpad has these gestures through `libmind::hid::Trackpad`
([211-DRV-0018](211-DRV-0018-macbook-trackpad-gestures.md)), but only from Wellspring packets over USB.

Which model the maintainer has is not known. A link key of type 0 (a combination key) comes from legacy pairing, which
the first Magic Trackpad uses, but nothing shown so far says which it is.

## Plan

Linux is the reference, at tag v6.12 (git.kernel.org, stable). From `drivers/hid/hid-magicmouse.c`, `drivers/hid/hid-ids.h`,
`net/bluetooth/hidp/core.c` and `hidp.h`, and `drivers/input/mouse/bcm5974.c` for the Wellspring's range, only the facts
of the formats are taken (they are GPL), not their code.

1. **`libmind::hid`: the gestures apart from the packets.**
   - `Trackpad` is now a Wellspring parser (`wellspring_fingers`) feeding `Gestures`.
   - `Gestures` is the engine of 211-DRV-0018. It is fed with fingers (tracking ID, X, Y, touching) and the button.
   - The fingers' centre moves the pointer only while the same tracking IDs touch. The Wellspring's fingers are numbered
     in their order, so its behaviour is the same as before.
2. **`libmind::hid::MagicTrackpad`: the touch reports.**
   - Report 0x28 (the first Magic Trackpad), 0xF7 (two of them in one: the first's length, then both) and 0x31 (the
     second).
   - After the report ID: the button at bit 0 of byte 1, a timestamp, then 9 bytes a touch (at most 15).
   - A touch's X is 13 signed bits from bit 0 of its byte 0. Y, growing upwards, is the 13 bits from bit 5 of byte 1.
   - The first model: the tracking ID in bits 6-7 of byte 6 and 0-1 of byte 7; the finger touches while the high four
     bits of byte 8 are not zero (Linux's rule; its comment says 0x20 may be a near reading).
   - The second model: the ID in the low four bits of byte 8; the finger touches while byte 3's top two bits are 10.
   - **Units.** Linux gives the first model X -2909..3167 over 130 mm and the second -3678..3934 over 160 mm: about 47
     units a millimetre. bcm5974 gives the MacBook's Wellspring 7 X -4750..5280. Its pad is about 105 mm wide (a published
     size, not measured here), so about 95 a millimetre. The touches are doubled, and the gestures' thresholds hold.
   - `reset` lets a held button go when the trackpad goes.
3. **`bt_host`: which device, and the switch.**
   - When a HID device's control channel opens, the boot protocol is set as before. Then its Device ID is asked on an
     SDP channel of ours: a Service Search Attribute request for PnP Information (0x1200), attributes 0x0200-0x0205.
     The answer is put together across continuations, logged once, and the channel closed.
   - Product 030E is the Magic Trackpad and 0265 the Magic Trackpad 2, under either of Apple's vendor IDs: 05AC
     (USB-IF, which Linux matches for the first) or 004C (Bluetooth SIG, for the second). Every other device keeps the
     boot protocol.
   - For a trackpad, on the control channel: Set Protocol (report), `[71]`. Once that is answered, SET_REPORT of the
     feature report that turns the touch reports on, as hid-magicmouse sends it through HIDP:
     - `[53, D7, 01]` for the first model;
     - `[53, F1, 02, 01]` for the second.
   - An error handshake to the switch is taken as an answer. Linux's comment: some devices answer «invalid report ID»
     and switch all the same.
   - The touch reports go up whole (`Up::Touch`). An empty one goes up when the trackpad goes.
4. **The pointer is never lost.** The trackpad is put back in the boot protocol, said once, when:
   - a pointer report (3 bytes or more after its ID) comes 2 s (`TOUCH_MS`) or more after the switch was answered, with
     no touch report before it. Linux's input mapping says the Magic Trackpad gives relative data until it is switched,
     so a touched trackpad that did not switch keeps sending such reports. A trackpad nobody touches sends nothing, and
     nothing is given up;
   - the report protocol or the switch is not answered in 3 s;
   - or the report protocol is refused.
5. **`bt_hci`** feeds `Up::Touch` to `mind::hid::MagicTrackpad` and its events to the input as the other pointers'.
   The minute's line counts touch reports.

**What is not done.**
- Not known until the run: whether the trackpad answers SDP and the switch, which model it is, how fast it reports.
  The gestures' speed steps are per report, set for the Wellspring's 8 ms, and are not tuned for it.
- Two trackpads at once would share one gesture engine in `bt_hci`.
- The Magic Mouse and other Apple multitouch devices are left in the boot protocol.

## Acceptance criteria

- [x] Host cases, `tests/magic_trackpad_host.rs` (reports built from the format, both models):
  - decoding with signs, IDs and contact;
  - reports that are no touches;
  - one finger moving;
  - a press with one finger (left) and with two (right);
  - a quick two-finger tap (a right click);
  - three fingers scrolling;
  - a double report;
  - the trackpad gone.
- [x] Host cases, `bt_host/tests/sdp_hid.rs`:
  - the Device ID request and its answer read;
  - a trackpad we paged, and one that reconnects, switched (`[71]`, then `[53, D7, 01]`), its touch reports up;
  - the second model's answer in two parts, `[53, F1, 02, 01]` and an error handshake;
  - the boot protocol again: pointer reports and no touches, the switch unanswered, the report protocol refused;
  - other devices, no record, an SDP error, no SDP channel: the boot protocol kept.
- [x] The cases from before pass unchanged: `tests/hid_host.rs` (the MacBook's gestures) and `bt_host`'s keyboard and
      mouse.
- [x] A mutation of the decoding fails the cases.
- [x] `02_build.sh` and all of `scripts/host_tests.sh` pass.
- [ ] The QEMU groups that start `bt_hci` pass.
- [x] On the Ryzen (MC-12.1), with the maintainer's trackpad:
  - the log shows its `DEVICE ID` line and `TOUCH REPORTS ON`;
  - his two-finger click is a right click, and three fingers scroll, as on the MacBook;
  - if the touch reports do not come, the pointer still works through the boot protocol.

## Progress (2026-11-29)

On `claude/700-BLT-0013-trackpad-gestures` (from `main` 369846cd9), on LEG9:
- `tests/magic_trackpad_host.rs`: 8 of 8. `tests/hid_host.rs`, unchanged: 21 of 21. `tests/lock_lights_host.rs`: 8 of 8.
- `bt_host`'s cargo suites (`--release`): 49 of 49. The 42 from before are unchanged, and `sdp_hid.rs` has 7 new cases
  (12 of 12).
- **Mutations**, each failing cases, then undone:
  - the second model's contact taken as any state: 2 cases fail;
  - Y's high bits shifted one place short: 1 case fails;
  - the first model's feature report `D7 00`: 3 cases fail;
  - the fallback on pointer reports removed: 1 case fails.
- `02_build.sh` passes, with `bt_hci` and `usb_hid` built.
- All of `scripts/host_tests.sh` exits 0: 294 `test result: ok`, none failed.
- The QEMU groups were not run here: the track's owner runs them.

## On the Ryzen (2026-11-29, bench-55)

Release 202611282243 = `claude/DRV-ryzen-bench-55-trackpad`: `main` 369846cd9 with this branch at 72aca3b79 and
700-BLT-0012. "x86: services, storage, audio" and "x86: keys, shell, tools" passed on that commit.
- `HID 001: DEVICE ID 05AC:030E, VERSION 0160 (USB-IF VENDOR ID): A MAGIC TRACKPAD`, then `TOUCH REPORTS ASKED FOR
  (HANDSHAKE 0)`: the maintainer's trackpad is the first Magic Trackpad.
- The Apple keyboard beside it: `DEVICE ID 05AC:0255 …: THE BOOT PROTOCOL KEPT`.
- **The maintainer** (MC-12.1): «да, двигается, правый клик двумя пальцами прботает (быстрое касание и клик нажатием), но
  нет клика по быстрому тапу одним пальцем. Прокрутка тремя пальцами работает». So the pointer moves, two fingers right
  click (by a tap and by a press), and three fingers scroll. A quick one-finger tap gave no click.
- **The one-finger tap, since:** a quick tap of one finger is a left click, as on macOS with "tap to click", in the
  engine shared with the MacBook (`Gestures`). A touch soon after it still holds the left button (the drag lock), and
  a tap while it is held still lets it go. `tests/hid_host.rs`'s two cases that said "one tap alone does nothing" now
  say it clicks. `tests/magic_trackpad_host.rs` has a case for both models; without the change, it fails.

**Bench-56** (release 202611290532, with the one-finger tap). The maintainer: «все работает, кроме п.2 - касание и
перетаскиваниек (клик и перетаскивание другим пальцем работает)». The tap clicked, but tap-then-touch did not drag. The
reading: the tap's click went out at once, so a program saw down, up and down again, a double click, before the drag.
- **The mend:** the tap's click is held back for `DOUBLE_TAP_MS` (300 ms), as libinput and macOS do.
  - A touch within that time is the drag lock, with no click before it.
  - With no touch, `Gestures::tick` sends the click. `bt_hci`'s loop calls it every turn (20 ms) and `usb_hid`'s every
    poll, since an untouched trackpad sends nothing.
  - A press of the pad sends a held-back click first.
- `tests/magic_trackpad_host.rs`: a new case for a tap then a moving touch (a drag, no click before it, none later).
  The tap's case now waits for `tick`. Taking out the click's cancel fails the drag case.
- `tests/hid_host.rs`: the MacBook's tap waits for `tick` too, and its drag-lock cases are as they were before the
  tap click.

**Bench-58** (release 202611291034: bench-57 with the notes of 44bc84097, the first 60 touches logged). The maintainer
did three taps and five tap-then-moving-touches, then: «готово - и касания сейчас работают, как ожидается». The notes:
- **His taps:** 36 to 117 ms each, and their travel at most 128 raw units, about 1.3 mm. Both are well inside `TAP_MS` 250
  and `TAP_TRAVEL` 200.
- **His tap-then-touch:** the touch began 102 ms and 161 ms after the tap, inside `DOUBLE_TAP_MS` 300. Both were
  `drag: true`, held through the drag (`LockKept`), and let go by a later tap (`LockLetGo`).
- **One touch in some twenty** was not a tap: 379 ms with a travel of 230.
- So the defaults suit his hand as they are. 700-BLT-0014 makes them settings.

All the gestures are now seen on the Ryzen (MC-12.1): the pointer, a one-finger tap, a two-finger tap and press, the
three-finger scroll, and a tap then a touch dragging.

## Related

- [700-BLT-0008](../issues-done/700-BLT-0008-classic-hid-host.done): the classic HID host, and the trackpad as a boot mouse.
- [211-DRV-0018](211-DRV-0018-macbook-trackpad-gestures.md): the MacBook's trackpad and its gestures.
- `libmind/src/hid.rs`, `bt_host/src/hid.rs`, `bt_host/src/sdp.rs`, `bt_hci/src/main.rs`.
