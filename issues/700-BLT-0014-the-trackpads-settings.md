# 700-BLT-0014 — The trackpad's settings: defaults in the gestures, a file the drivers read, a menu the user sets them in

**Type:** library (`libmind::hid`), drivers (`bt_hci`, `usb_hid`), with KRN (`init`'s scopes) and APP (the menu) · **Owner:** `BLT` · **Priority:** P2 · **Status:** open (2026-11-29) · **Blocked by:** KRN: the scopes of `data/input/` (asked 2026-11-29); APP: the menu (asked 2026-11-29) · **Main task:** [700](700-bluetooth.md) · **Constitution:** MC-3.1, MC-12.3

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

- [ ] Host cases: the parser (every key, the limits, a bad line, another version), and the gestures with settings other than the defaults (a longer double tap drags, tap-to-click off clicks nothing, two-finger scrolling).
- [ ] The drivers apply a change of the file within 2 s, with no restart (on the Ryzen with the Magic Trackpad; MC-12.1).
- [ ] The menu and the command change a value and the trackpad follows it (with APP's part).
- [ ] The defaults are those the bench's notes (700-BLT-0013) showed suit the maintainer's hand.

## Related

[700-BLT-0013](../issues-done/700-BLT-0013-the-apple-trackpads-gestures-over-bluetooth.done), [211-DRV-0018](211-DRV-0018-macbook-trackpad-gestures.md).
