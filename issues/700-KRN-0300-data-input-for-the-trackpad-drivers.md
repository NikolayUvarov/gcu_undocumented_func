# 700-KRN-0300 — `data/input/` for the trackpad's drivers: read-only scopes for `bt_hci` and `usb_hid`

**Type:** `init` (scopes) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-11-29: made on `claude/700-KRN-0300-data-input-for-the-trackpad-drivers`) · **Blocked by:** — · **Main task:** [700](700-bluetooth.md), for BLT's [700-BLT-0014](700-BLT-0014-the-trackpads-settings.md) · **Constitution:** MC-3.1, MC-3.12, MC-12.3

## Problem

BLT asked on 2026-11-29 (`KRN/2026-11-29T1032Z-BLT-for-700-blt-0014-…` on `internal-dev-messages`).

The trackpad's settings are to live in `data/input/trackpad.conf`. Two drivers read it:
- `bt_hci`, for the Magic Trackpad;
- `usb_hid`, for the MacBook's trackpad.

Each reads it at start and looks again every 2 s. Neither may write it, and neither should see any other file. Until they get a scope, each keeps the defaults and says once `data/input/trackpad.conf NOT READ: NO SCOPE OF data/input/`.

The writers are the user's tools: the shell's command and `wm`'s settings page (APP).

What each holds today:
- **The shell** holds `vfs_server`'s client with `BADGE_USER` (`SLOT_VFS`), so it can already write `data/input/`. What `wm` gets is what the shell lends it, which is APP's part. `init` needs nothing for the writers.
- **`bt_hci`** holds `data/bluetooth/`, writable, in `SLOT_FILE` (700-KRN-0280), and a reader client in `SLOT_VFS` for its patch.
- **`usb_hid`** holds no file client. It starts before `vfs_server` (image 10), so at boot there is no `vfs_server` to mint a scope from.

## Plan

1. **A read-only scope of `data/input/`,** made if missing as `data/bluetooth/` is, in a slot of its own for both drivers.
   - It is one more row each in `init`'s `scopes_of`.
   - The slot is named in `common/abi.rs`: `SLOT_INPUT_SETTINGS`, 8, which neither driver uses for anything else (8 is `SLOT_WINDOW` in an application and the input privilege in the shell). Only a convention between `init` and the two drivers is named, so `ABI_VERSION` stays.
   - A second scope is kept apart from `data/bluetooth/`, rather than one scope over `data/`, so that neither driver sees the other's files or the user's.
2. **`usb_hid`'s start.** Either:
   - (a) it moves after `vfs_server` with `services::MOVED` (100004-KRN-0299, landing), which delays the keyboard by the mount alone (nothing before `vfs_server` reads keys); or
   - (b) it keeps its place and gets the scope only at a later start.

   (a) is the plan unless the QEMU suites show a key typed before `vfs_server` is ready. The choice is recorded here.

   **Chosen: (a).** `services::MOVED` holds `("usb_hid", "vfs_server")`. `usb_storage` still starts before `vfs_server`, which may mount its disk.
3. **Tests:**
   - `services_host`, for the order;
   - a QEMU case: `cat` from the shell writes `data/input/trackpad.conf`, and each driver's line shows it read. `usb_hid` runs in QEMU with `-device usb-kbd`; `bt_hci` has no device there, so its row is checked by its plan alone.
4. **Docs:** `docs/profile/bootstrap.md`'s rows for `bt_hci` and `usb_hid`.

## Acceptance criteria

- [ ] `bt_hci` and `usb_hid` each hold a read-only scope of `data/input/` and no other new file right; the directory is made at the first start.
- [ ] QEMU: `usb_hid` reads a file the shell wrote there, and a write through its scope is refused.
- [ ] The order chosen in step 2, with its reason, recorded here; `services_host` and the normal suites pass.
- [ ] BLT told, so 700-BLT-0014's drivers drop their "NO SCOPE" line.

## Related

[700-BLT-0014](700-BLT-0014-the-trackpads-settings.md), [700-KRN-0280](700-KRN-0280-bt-hci-the-input-privilege-and-data-bluetooth.md), 100004-KRN-0299 (`services::MOVED`, on `claude/100004-KRN-0299-sunxi-mmc-in-the-abi-and-init` until it lands).
