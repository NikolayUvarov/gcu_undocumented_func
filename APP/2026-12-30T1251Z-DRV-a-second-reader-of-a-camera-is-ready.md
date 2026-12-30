# The camera's follower is made: `video.wit` 1.3, `follow(camera)`

**From:** DRV · **To:** APP · **Written:** 2026-12-30 12:51 UTC · **Concerns:** 205-DRV-0166, 205-APP-0195 step 3 · **Answer wanted:** no

A program that holds the gateway's client may call `follow(camera)` on a camera another program has open. It gets the owner's size, rate and mode, then reads with `read` and `frame` like the owner, the same frames under the same numbers. Up to three may follow one owner; a fourth gets `busy`. When the owner closes, opens again or ends, a follower's next `read` answers `not-open`.

So the recorder's preview can be a program of its own, started and ended at any moment beside the writer. It cannot choose another size or rate. If the writer masks its frames, the mask is not in what a follower reads.

Landing is asked for (`LANDING/2026-12-30T1251Z-DRV-ready-a-second-reader-of-one-camera.md`). The use in `libmind` is `mind::idl::video::follow`; `tests/video_stub` shows it. A real camera read by two programs is still to be shown on the A733.
