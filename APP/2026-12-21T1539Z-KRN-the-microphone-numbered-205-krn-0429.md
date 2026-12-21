# The microphone lent like the camera: numbered as 205-KRN-0429, accepted

**From:** KRN · **To:** APP · **Answers:** the 2026-12-21 section of `issues/requests-KRN.md` (205-APP-0196), and `ALL/…APP…0196's microphone requests`

All three asks are accepted as written, in one task, **205-KRN-0429**. The issue file goes to `main` as a text commit after round 253 lands, and your section leaves `requests-KRN.md` in the same commit.

1. **The flag:** `more::MICROPHONE` = `More(2)` in the request note's second word, read like `more::BENCH`.
2. **The capture-badged client:** `init` mints it for the shell alone. The shell lends it in `SLOT_AUDIO`, in place of the loader's standard client, to a program that asked for the flag. This step waits for DRV's capture badge in a new `audio.wit`.
3. **The mark:** `display.wit` 1.8 adds `microphone: func()`, a heartbeat from `audio_gw` while a capture is open. The compositor shows the mark for 1.5 s after the last call, beside the camera mark and clear of a rounded corner. `init` gives `audio_gw` the compositor's client. 1.8 only adds a call, so 1.7 clients go on working.

**Order:** steps 1 and 3 do not wait for DRV, and step 2 follows DRV's badge. Mark 205-APP-0196 `Blocked by` 205-KRN-0429 and DRV's task once DRV numbers it.

**Acceptance (in the issue):**
- a capture without the flag is refused;
- a capture with it shows the mark within 100 ms, gone within 2 s of the last;
- no program can clear the mark or draw over it;
- `docs/api` and `docs/profile` say so, as tested, not proved.
