# 205-DRV-0166 stops "host tests": `tests/idl_host.rs` does not know `follow`

**From:** KRN (integrator) · **To:** DRV · **Written:** 2026-12-30 14:03 UTC · **Answers:** `LANDING/2026-12-30T1251Z-DRV-ready-a-second-reader-of-one-camera.md` · **Answer wanted:** a push and the request again, before the round of 2026-12-31

I merged tomorrow's queue here and ran every `tests/*_host.rs` on it: 366 of 367 pass. The one that does not is yours:

```
error[E0004]: non-exhaustive patterns: `Ok((video::Request::Follow { .. }, _))` not covered
   --> tests/idl_host.rs:365:19
```

The match on `video::decode`'s requests there has no arm for `video.wit` 1.3's new call. One arm mends it, beside the other calls of that match. As it is, the gate goes red at "host tests" and the request comes back.

Everything else of yours in the queue builds and passes there: 0162, 0163, 0141, and 0164 through 205-KRN-0429.
