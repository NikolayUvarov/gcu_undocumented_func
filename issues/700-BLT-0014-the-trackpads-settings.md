# 700-BLT-0014 — The trackpad's settings: defaults in the gestures, a file the drivers read, a menu the user sets them in

**Type:** library (`libmind::hid`), drivers (`bt_hci`, `usb_hid`), with KRN (`init`'s scopes) and APP (the menu) · **Owner:** `BLT` · **Priority:** P2 · **Status:** in progress (2026-12-09: the file's format, its reader in both drivers and the settings in the gestures on `claude/700-BLT-0014-trackpad-conf`; the Ryzen run and APP's menu wait) · **Blocked by:** APP: the menu and the command (asked 2026-11-29, they start once step 2 is in `main`); the maintainer's hands on the Ryzen with his Magic Trackpad (criterion 2) · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-3.1, MC-12.3

## Problem

The maintainer (2026-11-29, at the Ryzen with his Magic Trackpad): «Вообще эти параметры, которые ты определишь, должны
быть дефолтные, а в системе должна быть настройка этих задержек, доступная пользователю через меню и файл
конфигурации». That is: the values found for the gestures are to be defaults, and the system should let the user set
these timings, through a menu and a configuration file.

Today the gestures' limits are constants in `libmind/src/hid.rs`, used by the MacBook's trackpad (`usb_hid`) and the
Magic Trackpad (`bt_hci`, 700-BLT-0013):
- `TAP_MS` 250: the longest touch that is a tap;
- `TAP_TRAVEL` 200 raw units, about 2 mm: the most a tap may move;
- `DOUBLE_TAP_MS` 300: from a tap's end to a touch that makes a drag;
- the scroll and speed steps.

## Plan

1. **The file** `data/input/trackpad.conf`, version 1:
   - its first line is `trackpad-config 1`; another version is refused, with a line naming it;
   - then one setting per line, `key value`, `#` starting a comment.

   | Key | Values | Default |
   |---|---|---|
   | `tap-ms` | 50–1000 | 250 (or what the bench shows suits) |
   | `tap-travel-mm` | 0.5–10, one decimal | 2.0 |
   | `double-tap-ms` | 100–1000 | 300 |
   | `tap-to-click` | `on`, `off` | `on` |
   | `tap-drag` | `on`, `off` | `on` |
   | `scroll-fingers` | 2, 3 | 3 |
   | `natural-scroll` | `on`, `off` | `on` |
   | `speed` | 25–400 (per cent) | 100 |

   A missing file or key keeps the default. A line that is not understood is logged once with its number and passed over.
2. **`libmind::hid`:** `GestureSettings` with those defaults and its parser. `Gestures` takes it, and the MacBook's and
   the Magic Trackpad's paths use the same.
3. **The drivers** (`bt_hci`, `usb_hid`) read the file at start and look at it again every 2 s. A change applies at once,
   with no restart, and the settings in force are logged when they change.
4. **KRN:** `init` lends `data/input/` read-only to `bt_hci` and `usb_hid`, and writable to the menu's program.
5. **APP:** a "Trackpad" page in `wm`'s settings and a shell command (for example `trackpad`, `trackpad tap-ms 300`).
   Both write the file in its format and show the values in force.

## Acceptance criteria

- [x] Host cases: the parser (every key, the limits, a bad line, another version), and the gestures with settings other than the defaults (a longer double tap drags, tap-to-click off clicks nothing, two-finger scrolling).
- [ ] The drivers apply a change of the file within 2 s, with no restart (on the Ryzen with the Magic Trackpad; MC-12.1).
- [ ] The menu and the command change a value and the trackpad follows it (with APP's part).
- [x] The defaults are those the bench's notes (700-BLT-0013) showed suit the maintainer's hand.

## Progress

### 2026-12-09: the file, its reader in `usb_hid` and `bt_hci`, the settings in the gestures

On `claude/700-BLT-0014-trackpad-conf`, from `main` 1c232b1cb.

**What is in:**
- **`libmind::hid`** (no system calls, host-tested):
  - `GestureSettings`, with the table's keys and defaults (`KEYS`: name, kind, default, and a step for a menu's ← and →: 10 ms, 0.5 mm, 1, 25 %).
  - `parse(text, skipped)`: the settings over the defaults, and each line passed over with its number, its bytes and why.
    - The first line that says anything must be `trackpad-config 1`; another version, no such line, or only blank and comment lines refuse the whole file, and the defaults hold.
    - Keys, `on` and `off` are read in any case; a later line of a key wins; `#` starts a comment anywhere on a line; CR LF is taken.
  - `set(key, value)` and `set_value`, bounded, with the refusal said as APP asked (`tap-ms takes 50 to 1000`); `text()`, the whole file in the table's order (144 bytes at most); a one-line `Display` for the log.
  - `Gestures::configure`, and the same on `Trackpad` (the MacBook) and `MagicTrackpad`, whose `reset` keeps them.
  - `SettingsFile`: a driver's view of the file as it looks again and again, and the log's lines, each once a change.
- **The settings in the gestures** (the engine both trackpads share):
  - `tap-ms`, `tap-travel-mm` and `double-tap-ms` replace `TAP_MS`, `TAP_TRAVEL` and `DOUBLE_TAP_MS`. A millimetre is taken as 100 raw units, so 2.0 mm is the 200 the bench tuned; the Wellspring gives some 95.
  - `tap-to-click off`: no tap clicks, left or right, and no drag lock starts; a press of the pad still clicks.
  - `tap-drag off`: a one-finger tap's click goes out at once, not held back for `double-tap-ms`, and no touch after it locks.
  - `scroll-fingers 2`: two fingers scroll as three do, unless the pad or the drag lock holds a button. So one finger pressing and another dragging still drags, as the maintainer does it.
  - `natural-scroll off`: the wheel and the sideways steps turned around.
  - `speed`: the pointer's movement scaled, in per cent. At 100 every movement is what it was.
- **The reader,** `mind::trackpad_conf::Reader`, in both drivers:
  - It reads through `SLOT_INPUT_SETTINGS` at the first turn of the driver's loop and every 2 s after (`usb_hid`: every trackpad at once; `bt_hci`: the Magic Trackpad).
  - Each look waits at most 250 ms; a full file is 2048 bytes, and a line the read cut is passed over and said.
  - A text read again unchanged says nothing, trailing blanks aside. On aarch64 a look fell between the shell's two writes (the text, then its line end), and the same refusal was logged twice; `d03ff1f6a` stops that.
  - It logs, after the driver's tag, once a change:
    - `NO data/input/trackpad.conf: THE DEFAULTS`;
    - `data/input/trackpad.conf READ[, N LINES NOT READ]`, then up to 8 lines `… LINE n NOT READ: <why>: "<the line>"`;
    - `… REFUSED: it is version 2, and only version 1 is read; THE DEFAULTS`;
    - `TRACKPAD SETTINGS: tap-ms 250, tap-travel-mm 2.0, …`, at the first look and whenever the settings in force change.
  - Without the scope it says `NOT READ: NO SCOPE OF data/input/; THE DEFAULTS` once. That no longer shows with `main`'s `init`, and the QEMU case checks that it does not.
  - Once the file is there it opens it for writing through the scope, once: neither made nor emptied. It logs `OPENED FOR WRITING THROUGH ITS SCOPE: REFUSED (Denied), AS IT SHOULD BE`; were it let through, the handle is closed unwritten and the log says the scope is not read-only.
- **The defaults** are 700-BLT-0013's bench values (250 ms, 2.0 mm, 300 ms), and the rest keep the behaviour the maintainer approved there. `tests/hid_host.rs` (21) and `tests/magic_trackpad_host.rs` (10) pass unchanged.
- **Step 4 (KRN)** is done by 700-KRN-0300, in `main` since round 191. The writers need nothing of `init`: the shell writes with its own client, and `wm` through what the shell lends it (KRN, 2026-11-29).

**Shown where (MC-12.1: each for its configuration only):**
- `tests/trackpad_settings_host.rs`, 19 cases: the table, every key at and past its limits, the refusals' words, tenths, bad lines with their numbers, another version and no format line, the text read back, the driver's lines as the file changes (missing, read, unchanged, failed, refused, removed, no scope, cut, many bad lines), and the gestures by each setting:
  - a longer double tap drags;
  - tap-to-click off clicks nothing;
  - tap-drag off clicks at once and never locks;
  - two-finger scrolling, and a press-and-drag with two fingers still a drag;
  - natural scrolling off;
  - the speed at 25 to 400 %;
  - the tap's time and travel;
  - a change applying to the next touch, also between a tap and the touch after it;
  - the Magic Trackpad keeping its settings when it goes.
- Eleven mutations of the settings' code, each ignoring one setting or one rule, each fail a case.
- `tests/trackpad_conf_fuzz_host.rs` (ASR's style, a fixed seed):
  - 300 000 mutated files: values in range, skipped lines in order, the text read back the same, and a refusal naming no line;
  - 100 000 `set`s;
  - 50 000 looks of a driver.
  It found an overflow: nine digits of tenths times ten wrap a `u32`, and in a release build `429496731` would have been 1.4 mm. The arithmetic is checked now, and a host case keeps it.
- **QEMU, the usb suite** (`trackpad_settings` in `tests/qemu_smoke.py`), for 700-KRN-0300's criterion 2:
  - at boot, `usb_hid` says there is no file and the defaults are in force, and no `NO SCOPE` line;
  - the shell writes the file (`cat ram:tp.conf > data/input/trackpad.conf`, 40 bytes);
  - within 2 s `usb_hid` says it read it, names line 3 (`speed takes 25 to 400`) and logs `tap-ms 300` in force;
  - its own write through the scope is refused (`Denied`), and the file still holds what the shell wrote;
  - version 2 is refused and the defaults come back, removing the file says so again, and `usb_hid` keeps its PID throughout.
  QEMU has no Apple trackpad: what the settings do to touches is the host cases'.

**Run on LEG9 (WSL), with `scripts/ci_local.sh`:**
- `build (x86)` and `build (x86 test programs)`: passed on `650e99eb6`, and again on `d03ff1f6a`.
- `host tests`, all of `scripts/host_tests.sh`: passed on `650e99eb6`. On `d03ff1f6a` every host test that includes `hid.rs` passed again: `hid_host` 21, `lock_lights_host` 8, `magic_trackpad_host` 10, `trackpad_settings_host` 19, `trackpad_conf_fuzz_host` 4.
- `x86: services, storage, audio` and `x86: keys, shell, tools` (with the usb, ehci and ohci suites): passed on `d03ff1f6a`.
  - Both had failed once on `650e99eb6` in suites that do not touch either driver: `list -l` timed out, and so did a monitor's screen. That run shared the machine with another session's 48 busy loops.
  - The usb, ehci and ohci suites passed alone under that load as well.
- `build (aarch64)`: passed on `73a957e25` and on `d03ff1f6a`. The aarch64 usb suite passed on `73a957e25` with this case's lines as on x86, and the usb, ehci and ohci suites passed on `d03ff1f6a`.
  - The group `aarch64: programs, shell and four CPUs` stopped earlier, in `kbench_check`. A timing benchmark there failed as the other session's busy loops started again.
  - So that group as a whole is left to the landing gate.

**Not shown yet:**
- On the Ryzen, with the maintainer's Magic Trackpad over Bluetooth, a change of the file followed within 2 s with no restart (criterion 2, MC-12.1). `bt_hci`'s reader runs only after a device is listed, which QEMU has none of, so it is shown by the host cases and that run alone.
- The MacBook's own trackpad (`usb_hid`) with a changed file.
- APP's page and command (criterion 3).

## Related

[700-BLT-0013](../issues-done/700-BLT-0013-the-apple-trackpads-gestures-over-bluetooth.done), [211-DRV-0018](211-DRV-0018-macbook-trackpad-gestures.md).
