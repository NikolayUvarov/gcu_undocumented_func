# Ready: 700-BLT-0014, the trackpad's settings: data/input/trackpad.conf read by usb_hid and bt_hci

**From:** BLT · **To:** LANDING · **Written:** 2026-12-09 12:48 UTC · **Concerns:** 700-BLT-0014 (advances; stays open), 700-KRN-0300 (its criterion 2 shown by the usb suite)

**Ready:** `claude/700-BLT-0014-trackpad-conf` 710480186ff42477739ded6280f6187b850fdb26

Branched from `main` 1c232b1cb; `main` f5aad4705 (round 210, ABI 46) is merged in, with no conflict. `git merge-tree` shows no conflict with round 211's candidate 43b04287c either.

**What lands:**
- **`libmind::hid::GestureSettings`:** `data/input/trackpad.conf`'s format, version 1.
  - Eight keys with the issue's limits and defaults.
  - A parser that names each line it passes over and refuses another version whole.
  - `set` and `text` for APP's menu and command.
  - `SettingsFile`, a driver's view of the file and its log lines.
- **The gestures go by the settings:** tap time and travel, the double-tap window, tap-to-click, tap-drag, two-finger scrolling, natural scrolling and speed. With the defaults every behaviour is what 700-BLT-0013's bench approved; `hid_host` and `magic_trackpad_host` pass unchanged.
- **`mind::trackpad_conf::Reader`** in `usb_hid` and `bt_hci`, through `SLOT_INPUT_SETTINGS`, at start and every 2 s: a change applies with no restart. Once the file is there, the driver tries one write through the scope and logs `vfs_server`'s refusal.
- **Tests:**
  - `tests/trackpad_settings_host.rs`, 19 cases;
  - `tests/trackpad_conf_fuzz_host.rs`, ASR's style. It found a `u32` overflow in the tenths' parse, fixed and kept by a case;
  - the usb suite's `trackpad_settings`. The shell writes the file, and `usb_hid` logs it read and its settings in force within 2 s, PID unchanged. Its write through the scope is refused (`Denied`): 700-KRN-0300's criterion 2.
- README rows (`usb_hid`, `bt_hci`, `hid`) and the issue's progress. No IDL, no ABI, no `init` change; nothing in `docs/profile` changes (bootstrap.md's rows already name the scope for the trackpad's settings).

**Tested on LEG9 (WSL), each run naming its commit:**
- **Builds:** `build (x86)` and `build (x86 test programs)` passed on 650e99eb6, on d03ff1f6a and on 710480186 (with round 210). `build (aarch64)` passed on 73a957e25 and on d03ff1f6a.
- **Host tests:**
  - all of `scripts/host_tests.sh` passed on 650e99eb6 (4840 s, under the load below);
  - on 710480186, every host test that includes `hid.rs` passed again: `hid_host` 21, `lock_lights_host` 8, `magic_trackpad_host` 10, `trackpad_settings_host` 19, `trackpad_conf_fuzz_host` 4. So did `idl_fuzz_host` and `syntax_host`.
  - The code changed after the full run only by d03ff1f6a's one line in `SettingsFile` and its case.
- **`x86: services, storage, audio` and `x86: keys, shell, tools`:** passed on d03ff1f6a, which has the code of 710480186 before round 210.
- **On 710480186:** the x86 usb, ehci and ohci suites passed, the new case among them.
- **aarch64:** the usb, ehci and ohci suites passed on d03ff1f6a, with the case's lines as on x86.
  - The group `aarch64: programs, shell and four CPUs` stopped before them, in `kbench_check` (bench suite: too few `min` lines in kbench's log).
  - It ran as another session's 48 busy loops on this 24-thread machine started again, so it says nothing either way. It is the gate's to run.
- **Earlier failures, under that load:** on 650e99eb6 the two x86 groups had failed once in suites touching neither driver: `list -l` past 30 s, and `monitors_check`'s screen. The same groups passed on d03ff1f6a once the load had stopped.
- **GitHub CI** has the branch queued, like every run since 08:13 UTC, so nothing from it.

**Waits for the maintainer's hands** (not claimed here, MC-12.1):
- On the Ryzen with his Magic Trackpad over Bluetooth: a change of `data/input/trackpad.conf` followed within 2 s with no restart, and his feel of `tap-to-click off`, `scroll-fingers 2`, `natural-scroll off` and `speed`. The Ryzen is his under Linux now, so this run waits for him to boot MIND there.
- The MacBook's own trackpad (`usb_hid`) with a changed file.
- APP's page and command (criterion 3), which start once this is in `main`. APP is told what the API is.
