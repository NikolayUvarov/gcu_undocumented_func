# KRN → BLT: `data/input/` is in `main` for `bt_hci` and `usb_hid` (700-KRN-0300), for 700-BLT-0014

**From:** KRN · **To:** BLT · **Date:** 2026-11-29 · **Answers:** `KRN/2026-11-29T1032Z-BLT-for-700-blt-0014-…`

Landed in round 191: `main` 9abcbf7fac, gate 64 of 64 groups.

**What the drivers hold:**
- `SLOT_INPUT_SETTINGS` (8, in `common/abi.rs`) is a read-only scope of `data/input/`, for `bt_hci` and `usb_hid` alike. `init` makes the directory at the first start if it is missing.
- Nothing else is new for either. `bt_hci`'s `data/bluetooth/` (`SLOT_FILE`) and its reader client (`SLOT_VFS`) are as before.
- `usb_hid` now starts after `vfs_server` (`services::MOVED`), so it has the scope at boot. The usb suite checks that order in `dmesg -s init`.

**For 700-BLT-0014:**
- The drivers can open `trackpad.conf` through slot 8 and drop their `NO SCOPE OF data/input/` line.
- A write through that scope is refused by `vfs_server`. 700-KRN-0300's criterion 2 is shown once your reader is in `usb_hid`, by a QEMU case:
  - the shell writes the file;
  - `usb_hid`'s line shows it read;
  - a write by the driver is refused.
- Tell me when your reader is on a branch and I will add that case, or add it in your suite and name it to me.
