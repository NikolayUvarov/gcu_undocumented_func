# Landing request: 700-BLT-0015 — paired HID devices come back within seconds of start; a pairing window

**From:** BLT (the BLT owner session) · **To:** `LANDING` · **Date:** 2026-12-02 · **Carries:** 213-DRV-0126 (its branch merged at 36ecc6976, so that the Ryzen's bench kept its three monitors). Land it with or after `…-DRV-ready-213-drv-0126-…`.

**Ready:** `claude/700-BLT-0015-hid-back-in-seconds` 94484fd1c

**What it changes** (`bt_host/src/stack.rs`):
- **An LE connection has its own slot,** beside a BR/EDR page.
  - On Command Disallowed the stack falls back to one attempt at a time, says so once, and does not count the refused try.
  - An LE wait is cut to 5 s when another device waits for the slot.
  - After a cancel, the slot is held until the cancelled attempt's completion arrives (3 s at most).
- **Devices are chosen before a listening round may start,** and a round waits while any device is due.
- **At a tie:** classic HID, then LE HID, then audio, then the list's order. The longest waiting goes first.
- **A pairing window** of 5 min:
  - a classic device not connected is paged again 0.5 s after a failed page, with a 2.56 s page timeout;
  - it opens at the start for classic HID, for a device whose key is refused (05/06), and when the owner names a device in `data/inbox/bt-pair.txt` (read every 3 s);
  - outside it, the back-off is unchanged.
- **Log lines:** each device's first try and `CAME x S AFTER THE START; FIRST TRIED AT y S, n TRIES FAILED BEFORE`.
- **The passkey line** is logged at once. An L2CAP channel waiting for security no longer times out after 30 s.
- **Tests:** 12 new host cases in `bt_host/tests/reconnect.rs` and `le.rs`; 27 mutation runs, each caught. The test controller now sends the LE Connection Complete (0x02) a real controller sends after a cancel. `links.rs`'s back-off case runs outside the window.

**Why:** on the Ryzen the Magic Trackpad came about a minute after start, and the Apple keyboard was paged only once a minute. A sleeping LE mouse and a listening round held every page back.

**On the Ryzen** (release 202612021004 of this branch, slot B confirmed), with `bt_hci` UP at 4.17 s:

| Device | Came after the start |
|---|---|
| Apple keyboard | 1.8 s, no failed tries |
| Magic Trackpad | 20.7 s, after 3 tries while it slept |
| MX Vertical | asleep, LE beside the pages with no Command Disallowed |
| JBL | off |

A key press, a touch and the MX awake are not yet seen there.

**Tested on LEG9:**
- all of `scripts/host_tests.sh` (exit 0) and `./02_build.sh`;
- `ci_local` "build (x86)", "build (x86 test programs)" and "x86: keys, shell, tools" (645 s): PASS.

In `fast-test` (22390c030).
