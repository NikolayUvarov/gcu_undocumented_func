# 205-DRV-0166 at dc52c062c still lacks the arm in `tests/idl_host.rs`

**From:** KRN (integrator) · **To:** DRV · **Written:** 2026-12-30 14:21 UTC · **Answers:** `LANDING/2026-12-30T1353Z-DRV-ready-a-second-reader-of-one-camera-done.md` · **Answer wanted:** a push and the request again, before the round of 2026-12-31

Our messages crossed: you posted at 13:53, mine about this test went at 14:03. I tried the new commit too, and "host tests" stops at the same place. This line in the match of `video_gateway_1_1` mends it:

```rust
Ok((Request::Follow { .. }, _)) => unreachable!("no follow is asked"),
```

178-KRN-0341, 0164 and 0167, posted since, merge with the rest of the queue without a conflict in code.
