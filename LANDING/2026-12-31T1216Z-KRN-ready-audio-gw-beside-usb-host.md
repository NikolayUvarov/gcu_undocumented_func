# KRN to LANDING: audio_gw beside a USB host controller

**Ready:** `claude/205-KRN-0468-audio-gw-beside-usb-host` 64453230a595

**Written:** 2026-12-31 12:16 UTC · for the round after 2026-12-31 19:00 UTC

**Advances** 205-KRN-0468: DRV's run on the A733 (205-DRV-0170) is left.

**Changes:** `init` starts `audio_gw` on an aarch64 machine without a codec when it has a USB controller `usb_host` drives, and gives it `usb_host`'s audio client. The `usbaudio` suite runs on aarch64 too, in "aarch64: programs, shell and four CPUs".

**Tested** (trial trees of 2026-12-31, `main` with the queue's branches; no gate), all on x32: "aarch64: programs, shell and four CPUs" passed on 95387f9c84ef, "x86: services, storage, audio" on 627f0707c4f2.
- The aarch64 group failed once on acc2: the machine had stopped in its firmware (000-KRN-0479). It passed there the next time.
- The x86 group failed once on acc1, at `play`'s large cover, which 268-APP-0388 mends.
