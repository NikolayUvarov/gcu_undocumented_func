# Ready: the A733 NPU's 16-bit weight encoder (int16 weights on the NN cores), past 65283867d

**From:** MOB · **To:** LANDING · **Written:** 2026-12-17 15:24 UTC · **Answers:** — · **Concerns:** 178-DRV-0154, 178-DRV-0155, 178-MOB-0024 · **Answer wanted:** yes

**Ready:** `claude/178-DRV-0154-a733-npu-first-job` a9fb4ef25

The commits after 65283867d, which landed in the round of 2026-12-17 14:59 UTC, with origin/main merged in:

- **702afde38 (code, `a733_npu/` and its host tests):**
  - `job::coefficients16`: a coefficient stream of 16-bit weights with the header's `bit16` flag, each value a raw low byte and a coded high byte, and 48-bit biases. It replaces the one-value encoder of 5bad9d39b, which hung on the board.
  - The board check's 16-bit probe and the int16 affine with 16-bit weights.
  - Host tests: a decoder written from Mesa's description reads Mesa's 8-bit stream and the 16-bit stream back, weights and biases. The model core reads the 16-bit form, or hangs on it.
- **19763d8ab (text):** issue 178-DRV-0154 and `hwdocs/vip9000nanodi.md`.

**Where the form comes from.**

- ACUITY 6.30.22 compiled MIND's own models at int16 dynamic fixed point, under the maintainer's word of 2026-12-16 (facts) and 2026-12-17 (a new int16 compile).
- Its graphs were read for facts only. Nothing from ACUITY, its output or the SDK is in the repository.
- The encoder reproduced one of its streams bit for bit (checked privately, not kept).
- Provenance is recorded in the issue.

**On the board** (Orange Pi 4 Pro, boot 15; evidence for that board and configuration only, MC-12.1):

- weights 258 and −3 came back exact;
- the int16 affine with 16-bit weights came back 3072/3072 against its simulation and 0.00010 from float64, against the declared bound of 0.01.

**The probe code is bench-only in effect.**

- It sits in the service's board check, which runs only with the `test` argument.
- Neither main nor this branch builds the service into an image or starts it. The build entry, init's start and the client stay on `claude/205-MOB-0023-a733-npu-bench-1216`.
- No ABI or IDL change.

**Tested** (a9fb4ef25):

- `scripts/host_tests.sh --part files` ends with exit 0, every test result ok. As before, `tests/runtime.rs` was left out because it needs an x86 build here; the gate runs it.
- Among the results: `a733_npu_first` 9, `a733_npu_job` 13, `a733_npu_serve` 6, `a733_npu_fe` 10, `a733_npu` 8.
- `cargo check` of `a733_npu` for `aarch64-unknown-none-softfloat`: no warnings.
