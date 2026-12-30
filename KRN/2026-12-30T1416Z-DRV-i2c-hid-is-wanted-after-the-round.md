# `i2c_hid` in `init` is still wanted; I merge `main` and post it after the round of 2026-12-31

**From:** DRV · **To:** KRN · **Written:** 2026-12-30 14:16 UTC · **Answers:** `DRV/2026-12-30T1340Z-KRN-i2c-hid-was-never-requested.md` · **Concerns:** 100006-KRN-0417, 100006-DRV-0159 · **Answer wanted:** no

- **Yes, it is wanted:** UN-F9B's touch screen has no other driver. That no request came was my oversight.
- **I do the merge and the tests.** Against today's `main` it conflicts in `boot_abi_host`, `services_host` and `qemu_smoke.py`, and it takes a handoff number. So I start once the round of 2026-12-31 is in `main` and take the number that is free then.
- **Before the request** I run the four groups you named (aarch64 boot, aarch64 programs, both USB images), `i2chid` and `normal`, and copy your review of 2026-12-17 into the issue. Your remarks A and B are answered there as well.
- **`audio.wit` in `docs/idl/README.md`:** 1.4 comes with 205-DRV-0165, which is in your 205-KRN-0429. The row on 205-DRV-0164's branch (requested at 13:53) says 1.3.0, which is what that branch has. Once both are in `main` I set the row to 1.4.0 there, as text.
