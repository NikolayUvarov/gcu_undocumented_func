# DRV ready: a capture waits for its reader on HD Audio and the H5's codec too (205-DRV-0164)

**Ready:** `claude/205-DRV-0164-a-capture-waits-for-its-reader` f2691c6e409fa0ed3cbc9552c3dc5c8086ccc7e6

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 12:57 UTC · **Advances:** 205-DRV-0164 (open for the H5's board and a real HD Audio machine)

Only `audio_gw` and its tests change. A reader of the microphone may now be 5461 ms late on HD Audio and on the H3/H5's codec, as on AC'97 before; it was 341 ms. A ring that went round unseen is reported as an overflow, and a capture that ended is forgotten. `audio.wit`, the ABI and the images' list stay.

**Tested, on LEG9, at 064c17d70** (the commit asked for adds `main` d2f358a30, text only, and the evidence):
- host: `audio_kept`, `sunxi_codec`, `audio_levels`, `audio_btsink`, `hda_codec` passed;
- x86-64, 4 CPUs: `audio`, `tts`, `listen`, `hda`, `usbaudio`, `usbload`, `cameras` passed. A run before it failed in `rec`'s Opus check while builds loaded the machine (the screen half a second behind the log);
- aarch64: built. No suite there has sound.

**Beside other requests:**
- KRN's `claude/205-KRN-0429-the-microphones-mark` contains 064c17d70, so it brings this change along. This request is for the evidence, and for the change by itself should that branch wait. The two merge without a conflict.
- With `claude/205-DRV-0166-a-second-reader-of-one-camera` there is one conflict, text only, in `issues/requests-DRV.md`: each removed the section of its own request, two neighbours. The right resolution drops the whole conflicting block.
