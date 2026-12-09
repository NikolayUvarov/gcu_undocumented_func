# 700-BLT-0015 — Paired HID devices come back within seconds of the start, not after a minute

**Type:** library (`bt_host`), driver (`bt_hci`) · **Owner:** `BLT` · **Priority:** P1 · **Status:** open (2026-12-09: in `main` since round 201; on the Ryzen the keyboard and the trackpad came within seconds when awake; left: the MX awake at the start, and the keyboard paired again with a passkey) · **Blocked by:** the Ryzen back on MIND Core (it has run Linux since 2026-12-03); the maintainer's hands (the MX woken at the start; a keyboard that forgot the Ryzen) · **Roadmap:** [700](700-bluetooth.md) · **Constitution:** MC-6.1, MC-12.1

## Problem

On the Ryzen on 2026-12-02 (the release of `claude/213-DRV-0126-hdmi-a-2-second` on `main` 00d228792), four paired
devices were listed: the JBL Flip 5 (audio), the MX Vertical (LE HID), the Apple keyboard (HID) and the Magic Trackpad
(HID). The maintainer saw that the keyboard and the trackpad did not connect. The ring shows:

```
[    4.208] UP: LISTENING EVERY 300 S
[   12.199] 28:FA:19:5C:A3:B7 CONNECTED: HANDLE 001, IT CAME TO US
[   24.516] ROUND: 16 LE AND 0 BR/EDR DEVICES HEARD; ...
[   24.516] C4:E7:E1:93:0C:C4: CONNECTING OVER LE (RANDOM ADDRESS)
[   54.517] C4:E7:E1:93:0C:C4: NOT ADVERTISING: CANCELLED
[   54.522] 7C:C3:A1:8B:45:E5: PAGING (HID)
[   59.644] 7C:C3:A1:8B:45:E5: NOT CONNECTED (STATUS 04), TRIED AGAIN IN 15 S
[   59.644] 70:CD:60:FC:92:AF: PAGING (HID)
[   61.666] 70:CD:60:FC:92:AF CONNECTED: HANDLE 002, WE PAGED IT
[   63.992] C4:E7:E1:93:0C:C4 CONNECTED OVER LE: HANDLE 010, WE PAGED IT
```

The trackpad came 57 s after `bt_hci` was up. The code (`bt_host/src/stack.rs`, `Stack::tick`) shows why:

1. **The listening round went first.** `data/bt-listen.txt` asks for rounds. At the start no link was up and no page
   was pending, so the round started (an LE scan of 10 s, then an inquiry of 10.24 s). No device is paged while a
   round holds the radio, so the pages waited from 4.2 s to 24.5 s.
2. **One connection attempt at a time, and an LE one waits 30 s.** `Stack::paging` held a BR/EDR page or an LE
   connection, never both. An LE connection waits `LE_CONNECT_MS` (30 s) for the device's advertising.
3. **The list's order put the mouse first.** All the devices were due at once, so the list's order broke the tie
   (700-BLT-0012). The mouse is listed before the keyboard and the trackpad, and it was asleep. It held the only
   slot from 24.5 s to 54.5 s.

Then the keyboard's page failed after its 5.12 s (it was asleep too), and only then was the trackpad paged.

**The maintainer's addition (2026-12-02, later):** his Apple keyboard has forgotten the Ryzen. Its old key is still in
`data/bluetooth`. He puts it into pairing mode, but it stays there only about 15 s. `bt_hci` pages it once a minute
after its back-off (`STILL NOT CONNECTED: 10 TRIES IN 10 MIN FAILED (THE LAST STATUS 04) … TRIED AGAIN EACH 60 S`),
so every page misses the window. He asks for a pairing window:
- a listed HID device not connected, or whose key failed, is paged often enough to meet a 15 s pairing mode;
- this runs for five minutes after the start, and again for five minutes when the owner asks through a file;
- the long back-off stays outside the window;
- the passkey line is said the moment it comes, and the passkey request lives as long as the HCI allows.

## Plan

- **The LE connection gets its own slot.** It runs beside a BR/EDR page, so an asleep LE device never holds the
  pages back.
  - The HCI specification refuses a second LE Create Connection while one is pending. It does not tie LE Create
    Connection to a BR/EDR page. A dual-mode controller pages and initiates in its own schedule, and our initiator
    scans 30 ms in 60 ms.
  - A controller that refuses one while the other is pending answers Command Disallowed (0C). Then the stack makes
    one attempt at a time from that point and says so once. The refused try is not counted as a failure. It goes
    next, as the device due longest.
- **No device holds a slot that another needs.** An LE wait is cut to `LE_TURN_MS` (5 s) when another device waits
  for its slot: another LE device, or, one at a time, any device. A BR/EDR page ends itself after the page timeout
  (5.12 s).
- **The slot stays held after a cancel** until the cancelled attempt's LE Connection Complete arrives, or 3 s pass.
  A cancelled attempt's failure then can never be taken for the next one's.
- **Pages before the listening round.** The next device is chosen before the round may start. A round waits while
  a device is due or a connection is being made.
- **HID before audio.** Of the devices due at the same time, the HID devices go first, then the LE ones, then the
  audio ones. The list's order breaks the remaining ties. The device due longest still goes first (700-BLT-0012).
- **The back-off is kept:** 15, 30 and 60 s after BR/EDR failures, 2 s for an LE device.
- **A pairing window of `WINDOW_MS` (5 min).** While it lasts, a classic device that is not linked is paged again
  `WINDOW_RETRY_MS` (0.5 s) after a failed page, not after its back-off. Each page after its first gets the page timeout
  `WINDOW_PAGE_TIMEOUT` (0x1000 slots, 2.56 s: both page trains of a device that scans every 1.28 s). So a page starts
  about every 3 s, and any 15 s holds two pages or more, one of them whole, even beside a speaker's pages.
  - It opens for every classic HID device at the start.
  - It opens for a device whose key was refused (05 or 06).
  - It opens for a device the owner names in `data/inbox/bt-pair.txt`, a line an address. `bt_hci` reads that file
    every 3 s. A delivery that changes its text or time is a new ask. A device not listed, or an LE one (looked for every
    2 s anyway), gets no window, and the line says why.
  - When a window ends with the device not connected, one line says so, and its back-off (60 s after three failures)
    comes back.
- **The passkey.** `TYPE nnnnnn ON IT, THEN ENTER` is said in the step its event comes, as before. An L2CAP channel a
  device asked for before the link was secure no longer times out after 30 s while it waits. The link's security, or its
  end, ends it. So a passkey typed slowly still opens the device's channels. The host sets no other limit on the
  pairing; the controller's and the keyboard's own timeouts stay theirs.
- **One line a device** says when it first came after the start: how long after the start it came, when it was
  first tried, and how many tries failed before. The first try's own line says how long after the start it was made.

## Acceptance criteria

- [x] Host cases (`bt_host/tests/reconnect.rs`) against a model controller:
  - the Ryzen's list, with the mouse asleep (its LE connection never completes) and the keyboard asleep (its pages
    fail after 5.12 s): the trackpad is paged and connected within 10 s of the start, while the mouse's LE
    connection is pending;
  - listening asked: the pages and the LE connection go before the round, and the round runs once nothing is due;
  - the order: at a tie, a HID device before an audio one;
  - a controller that refuses concurrent attempts (Command Disallowed): the stack makes one at a time, the trackpad
    still comes within 15 s, and the mouse's refused try is not counted as a failure;
  - two LE devices, one asleep: the other is connected within `LE_TURN_MS` and a few seconds;
  - the back-off: an asleep speaker is paged again after 15, 30 and 60 s, and so is the keyboard once its window is
    over;
  - the line for each device: when it came, when it was first tried, how many tries failed;
  - the start's pairing window: an asleep keyboard's pages; any 15 s of the window holds two or more, one whole; the
    first page full and the rest short; the window's end said once;
  - the owner's ask: a keyboard that forgot us, in pairing mode for 15 s at a time its back-off would miss, is caught.
    Its old key is refused, it pairs again with a passkey said in the step it was shown, and the link waits the minute
    the typing takes;
  - the asks file: a new or changed file is an ask, the same file read again is not;
  - a channel held for security waits 70 s for a passkey and is admitted after.
- [x] Each new check fails with its code removed (mutation checks).
- [x] `bt_host`'s suites and all of `scripts/host_tests.sh` pass, and the CI groups "build (x86)", "build (x86 test
      programs)" and "x86: keys, shell, tools" pass.
- [ ] On the Ryzen (MC-12.1): the trackpad, and the MX when it is awake, come within a few seconds of `bt_hci`'s UP.
      The log has each device's first try and the time it came.
- [ ] On the Ryzen (MC-12.1): the Apple keyboard, put into pairing mode within a window, is paired again. The passkey
      line comes, he types it, and the keyboard types into MIND Core. Not needed on 2026-12-02: the keyboard had kept
      its key. It connected with it at 09:55 UTC and again at this release's start.

## Progress (2026-12-02)

On `claude/700-BLT-0015-hid-back-in-seconds`: 68d11fce1 (this issue), 2ca6d69e8 (the order), b08d1bd75 (the pairing
window). 36ecc6976 merges `claude/213-DRV-0126-hdmi-a-2-second` (a0f109707, not in `main` yet), so that the Ryzen keeps
its three monitors. The landing request names that dependency. On LEG9:
- `bt_host`'s cargo suites pass, `reconnect.rs` 8 of 8. With each piece of the change removed in turn, a case fails:
  - one slot for both transports;
  - the round before the choice;
  - a round not held back by a device due;
  - no rank;
  - no one-at-a-time fallback;
  - no LE turn;
  - no hold after a cancel;
  - no lines;
  - a flat back-off;
  - no window pace;
  - no short page, or a short first page;
  - the owner's ask ignored;
  - no start window;
  - no window-over line;
  - pending channels timed out;
  - the asks file re-read as new, or its time ignored;
  - no window after a refused key.
- All of `scripts/host_tests.sh` exits 0: 309 `test result: ok`, none failed.
- `02_build.sh` passes. The CI groups "build (x86)", "build (x86 test programs)" and "x86: keys, shell, tools"
  (645 s) pass.

**On the Ryzen:** release 202612021004 of 36ecc6976, slot B confirmed at 10:10:07 UTC. `bt_hci` was UP at 4.17 s,
and the times below are from its start. The JBL was switched off and the MX asleep throughout.

| Device | First tried | Came | Lines |
|---|---|---|---|
| Apple keyboard (HID) | 0.1 s | 1.8 s | `CAME 1.8 S AFTER THE START; FIRST TRIED AT 0.1 S, 0 TRIES FAILED BEFORE`; encrypted with its kept key, `HID 001: READY` |
| Magic Trackpad (HID) | 1.8 s | 20.7 s | three pages failed while it slept: the first full, then two of 2.56 s, 0.5 s apart (its pairing window); the fourth took it: `CAME 20.7 S AFTER THE START; FIRST TRIED AT 1.8 S, 3 TRIES FAILED BEFORE` |
| MX Vertical (LE HID) | 0.1 s | — | asleep: 30 s waits 2 s apart, summed each 10 min (`41 IN A ROW` at 1314 s) |
| JBL Flip 5 (audio) | 7.0 s | — | off: status 04 after 5.12 s, then after 15, 30 and 60 s |

- The RTL8852B made a page and an LE connection at once: the keyboard was paged at 4.376 s, beside the MX's LE
  connection from 4.378 s. The keyboard connected at 6.050 s. There was no Command Disallowed, so no fallback.
- No listening round ran before the devices. With links up, none runs at all, as before.
- Not seen yet: the MX awake (none clicked it in 31 minutes), and a key press or touch after the start (no `HID
  REPORT` line by 1916 s).

## Progress (2026-12-09)

**In `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit 94484fd1c), with the gate of that round green.

**Three more boots on the Ryzen** with this code, read through the server, all with the JBL off. Release 202612021324
(`claude/213-DRV-0127-usb-c-displayport`, which has this branch) and the bench release 202612021426 (`861a7cf73578`,
boots 142 and 143). Times from `bt_hci`'s UP:

| Boot | Apple keyboard | Magic Trackpad | MX Vertical (LE) |
|---|---|---|---|
| 202612021324 (its first 108 s read) | 23.6 s, 3 tries failed (asleep) | 20.1 s, 1 failed | not by 108 s |
| 142 (55 min) | 23.6 s, 4 failed (asleep) | 6.6 s, none failed | 1395.2 s, 43 failed |
| 143 (3 h 5 min) | 0.7 s, none failed | 24.7 s, 5 failed (asleep) | not at all |

- **Awake, each HID device came within seconds:** the keyboard in 0.7 s (boot 143) and 1.8 s (release 202612021004),
  the trackpad in 6.6 s (boot 142), each at its first try.
- **Asleep, each was paged within its pairing window**, about every 3 s, and came when it woke: 20 to 25 s.
- **The MX came once,** in boot 142 at 1399.7 s: `CONNECTED OVER LE … WE PAGED IT`, encrypted with its key, `HID READY`
  at 1401.2 s. When it woke is not known, so "within a few seconds" of its wake is not shown.
- **A touch was read** in boot 142: `HID REPORT 1 TOUCH: … -> 1 INPUT EVENTS, 0 REFUSED` at 942.5 s.

**Left:**
- **The first criterion's MX part:** the MX awake when `bt_hci` comes up, for example clicked during the boot.
- **The second criterion:** the keyboard had kept its key at every start, so the passkey path has not run on the Ryzen.
  It needs a keyboard that has forgotten the Ryzen, put into pairing mode within a window.
- **Both** need the Ryzen back on MIND Core (it has run Linux since 2026-12-03 17:17 UTC, and its MIND agent is offline)
  and the maintainer's hands.

## Related

- [700-BLT-0012](../issues-done/700-BLT-0012-the-device-due-longest-is-paged-first.done) (the device due longest
  first), [700-BLT-0011](700-BLT-0011-quiet-reconnect-tries.md) (quiet tries), [700-BLT-0009](../issues-done/700-BLT-0009-le-pairing-and-hid-over-gatt.done)
  (the LE central).
- [213-DRV-0126](../issues-done/213-DRV-0126-hdmi-a-2-second-when-the-firmware-holds-hdmi-a-1.done) (done, in `main`
  since round 201): the release the Ryzen ran on 2026-12-02.
