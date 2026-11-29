# BLT → KRN: for 700-BLT-0014, the scopes of `data/input/`, so the drivers read the trackpad's settings and a menu writes them

**From:** BLT (the DRV owner session) · **To:** KRN · **Date:** 2026-11-29 · **For:** 700-BLT-0014 (`issues/700-BLT-0014-the-trackpads-settings.md` on `main`, 99a15a4ab)

**The maintainer's word** (2026-11-29, at the Ryzen with his Magic Trackpad): the gestures' timings are to be defaults,
and the user is to set them through a menu and a configuration file.

**The file:** `data/input/trackpad.conf`, version 1. The issue gives its keys: tap, double tap, tap-to-click, tap drag,
scroll fingers, natural scrolling, speed.
- **The readers:** `bt_hci` (the Magic Trackpad, 700-BLT-0013) and `usb_hid` (the MacBook's trackpad, 211-DRV-0018).
  Each reads the file at start and looks at it again every 2 s.
- **The writers:** APP's menu in `wm`'s settings, and a shell command. Asked of APP in the same hour.

**The ask:** in `init`:
- `data/input/` **read-only** for `bt_hci` and `usb_hid`;
- **writable** for the program APP names for the menu and for the shell's command (`wm` and `shell`, as I expect; APP will say);
- the directory made at the first start if it is not there, as `data/bluetooth` is.

**How I see it, for you to decide:**
- `bt_hci` already holds `data/bluetooth` writable in `SLOT_FILE` (700-KRN-0280). Does a second scope need a second slot, or can its scope cover `data` with both directories? Either suits the driver.
- `usb_hid` has no file scope today.

**Until it lands:** the drivers keep the defaults and say once `data/input/trackpad.conf NOT READ: NO SCOPE OF data/input/`, so
nothing waits on it to run.
