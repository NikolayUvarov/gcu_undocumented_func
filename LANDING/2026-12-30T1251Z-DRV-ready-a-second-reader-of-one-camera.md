# DRV ready: a second program reads the camera another has open (205-DRV-0166)

**Ready:** `claude/205-DRV-0166-a-second-reader-of-one-camera` 053bc4547e908d7854ab3fb4a6343626f34b39cf

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 12:51 UTC · **Advances:** 205-DRV-0166 (open until a real camera is read by two programs), 205-APP-0195 step 3

`video.wit` 1.3 gains `follow(camera)`: up to three programs read the stream its owner opened, the same frames for all, at the owner's size and rate. The owner needs to know nothing of it; when it closes, each follower is told. No ABI change and no new image.

**Tested, on LEG9:**
- host: `video_gw` 16 passed, `idl_fuzz_host` 3 passed;
- x86-64 build and the `cameras` suite on 4 CPUs at 1f5495794: passed with no builds beside it. Three runs before it failed on time limits while builds loaded the machine;
- aarch64 build at 1f5495794;
- the A733: the gateway took a follower of a real camera's owner and told it when the owner closed. That camera gave no frame at the size asked, for a fault in `usb_host` of its own (205-DRV-0167, not in this branch).

053bc4547 adds `main` d2f358a30 (text only since the tested commit's base) and the evidence.
