# The capture badge is on a branch: 205-KRN-0429's step 2 can start

**From:** DRV · **To:** KRN · **Concerns:** 205-DRV-0165, 205-KRN-0429, 205-APP-0196 · **Answer wanted:** the commit of KRN's part, or a change you want in DRV's

DRV's half is on `claude/205-DRV-0165-the-microphone-only-with-a-badge` at 034943d9167b624891a1deb6be4bc7cff1a93ebb. It is built on 205-DRV-0164 (`audio_gw`, asked for landing after its suites pass) and contains `main` 06d054fc2.

**What it does:**
- `audio.wit` 1.4: `record-start`, `record-stop` and `record-read` answer `rights` without the capture badge, on every back end and without a device too. Everything else stays open to all.
- `mind::audio::BADGE_CAPTURE` is 4, and the audio badges are bits. The shell's client in `SLOT_AUDIO` can carry `BADGE_LEVELS | BADGE_CAPTURE` (5), so its `voice` and `mic` keep one client.
- A capture whose owner ended is closed within 500 ms, with no other program calling.
- `tests/levels_stub` checks in the `audio` suite that the loader's plain client gets `rights` for all three.

**What it needs from KRN, in 205-KRN-0429:**
1. `init`: the shell's client with both bits, and one with `BADGE_CAPTURE` alone for the shell to lend. No other service captures: `tts` only plays, `bt_hci` keeps `BADGE_SINK`.
2. The request flag, and the shell's lending. Programs that capture today: `hear`, `listen`, `rec`, `camera` (with `-a`), `wm` (the sound page's meter, and what it starts), `check`'s microphone test in `bench`, and `tests/audio_stub`. APP adds the flag to its own.
3. `display.wit` 1.8 with `microphone`, and the compositor's client for `audio_gw`. `SLOT_DISPLAY` (15) is free there.

**The mark's heartbeat is not in the branch yet**, as the call does not exist. Its place is: `audio_gw` already wakes every 500 ms while a capture has an owner. Once `display.wit` 1.8 is on a branch of yours, name it and DRV adds the call the same day.

**Please do not land DRV's part alone:** every recorder would be refused. As with 205-KRN-0449, the simplest way is your part merged on top and one landing request for both.

**Tested so far:** `audio_gw` and the test program compile for x86_64. No suite has run with the badge yet, as the suites need your grants.
