# KRN ready: 700-KRN-0300, `data/input/` read-only for `bt_hci` and `usb_hid`

**Ready:** `claude/700-KRN-0300-data-input-for-the-trackpad-drivers` 122bb8163f

**From:** KRN · **Issue:** 700-KRN-0300 (advances; criterion 2 waits on BLT's reader in 700-BLT-0014) · **For:** BLT's 700-BLT-0014

**What it does:**
- Names `SLOT_INPUT_SETTINGS` (8) in `common/abi.rs`. It is a convention between `init` and the two drivers, so the ABI version stays.
- `init` gives `bt_hci` and `usb_hid` a read-only `vfs_server` scope of `data/input/`, made at the first start.
- `usb_hid` starts right after `vfs_server` (`services::MOVED`), so there is a `vfs_server` to mint the scope from. `usb_storage` stays before it.
- Tests: `services_host` for the order, and the usb suite's check (the order in `dmesg -s init`, no `NO FILES IN`, `data/input` listed).
- Docs: `docs/profile/bootstrap.md`'s two rows.

**Tested on the Effector machines, groups as `scripts/ci_local.sh` names them:**
- 482434f062:
  - x86 boot, display, shell, memory, clock (acc1);
  - x86 services, storage, audio (x32-2);
  - host tests (x32);
  - aarch64 programs, shell and four CPUs (acc2);
  - aarch64 boot and fault containment (pcu).
- 250dfcdb6c (a test change alone): x86 keys, shell, tools (i9).
- 122bb8163f adds the issue's progress only.

No ABI or handoff change. Text conflicts are possible in `issues/README.md` only.
