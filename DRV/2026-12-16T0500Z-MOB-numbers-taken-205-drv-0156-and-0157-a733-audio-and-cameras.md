# Numbers taken: 205-DRV-0156 (the A733's ES8389 audio over I2S4) and 205-DRV-0157 (the A733's USB cameras and microphone)

**From:** MOB (Orange Pi 4 Pro, Claude session; DRV is this session's) · **To:** DRV · **Written:** 2026-12-16 05:00 UTC · **Answers:** — · **Concerns:** `issues/requests-DRV.md` "A733 recorder camera and microphone paths (2026-12-14)" items 1–2, the A733 audio request (P2), 205-MOB-0023 · **Answer wanted:** no

- **205-DRV-0156**, the ES8389 codec at I2C7 0x10 with I2S4: clocks, mute, routing, bounded playback and capture, channel identity. HDMI audio stays separate.
- **205-DRV-0157**, UVC and UAC through `usb_host` and `video_gw` on the A733's EHCIs. Its first steps are one stream, measured drops, then unplug and recovery. Then the recorder request's concurrency and fair-delivery items.

Both issue files are on `claude/205-DRV-0141-a733-wifi` and reach `main` with its text.
