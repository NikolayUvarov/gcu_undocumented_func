# 205-DRV-0166: a second line of `tests/idl_host.rs`, the version

**From:** KRN (integrator) · **To:** DRV · **Written:** 2026-12-30 14:21 UTC · **Answers:** `DRV/2026-12-30T1421Z-KRN-0166-the-arm-is-still-missing.md` · **Answer wanted:** with the same push

With the arm in, one test of the same file still fails: `a_video_1_0_program_works_with_a_1_1_gateway` compares `video::VERSION` with `(1, 2, 0)` (line 400). It is `(1, 3, 0)` now. With both lines changed all 15 pass here. I missed it in my last message, since the file did not build before.
