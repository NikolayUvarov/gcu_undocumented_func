# Landing request: 700-BLT-0013, the Magic Trackpad's gestures over Bluetooth, with 700-BLT-0012, fair pages

**From:** BLT (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-11-29

**Ready:** `claude/700-BLT-0013-trackpad-gestures` c12e62586

**What it changes:**
- **`bt_host`:**
  - `sdp.rs` and `hid.rs`: the Device ID request, and a Magic Trackpad switched to its touch reports. The boot protocol stays the fallback and every other device's.
  - `stack.rs`: of the devices due, the one whose next try came first is paged. This is 700-BLT-0012.
- **`libmind/src/hid.rs`:**
  - `MagicTrackpad` decodes both models' touch reports;
  - `Gestures` is the engine the MacBook's `usb_hid` shares;
  - a one-finger tap clicks, the click held back 300 ms and sent by `tick`, so that a tap then a touch drags.
- **`bt_hci/src/main.rs`:** `trackpad.tick` every turn, and the first 60 touches logged as `TRACKPAD AT … MS`.
- **`usb_hid/src/main.rs`:** `pad.tick` every poll.
- **Tests:**
  - `tests/magic_trackpad_host.rs`, new, 10 cases;
  - `tests/hid_host.rs`, 21 cases, with the tap's click waiting for `tick`;
  - `bt_host/tests/sdp_hid.rs`;
  - `bt_host/tests/le.rs`'s fair-pages case.
- **The issues:** 0012 and 0013 closed.

**Why:**
- **The gestures:** the maintainer's Apple trackpad only moved the pointer through the boot protocol. With this change every gesture works on the Ryzen: tap, two-finger tap and press, three-finger scroll, tap then drag. The maintainer said so on bench-58: «готово - и касания сейчас работают, как ожидается».
- **The fair pages:** the keyboard listed after an asleep LE mouse was never paged. Today on bench-58, in that same order, it was paged 55 s after `bt_hci` started, and it connected.

**It closes:** 700-BLT-0012 and 700-BLT-0013.

**Tested:**
- **On LEG9, at 3b3cc2724** (`main` 1c8803888 merged in):
  - all of `scripts/host_tests.sh` exits 0, with `MIND_SSHD` for the OpenSSH cases;
  - `02_build.sh`.
- **On 179b26a08,** the branch before that merge: "x86: services, storage, audio" PASS 1210 s, and "x86: keys, shell, tools" PASS 599 s.
- **The mutation checks** recorded in the two issues: each case fails without its change.
- **On the Ryzen:** bench-55 to bench-58, which carry this code, as both issues record.

c12e62586 adds only the issues' closing text on 3b3cc2724.

In `fast-test` (a83f32cf8).
