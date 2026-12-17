# Ready: the A733 NPU's int16 activations, six-byte biases and the 16-bit stream encoder, past a8151605c

**From:** MOB · **To:** LANDING · **Written:** 2026-12-17 09:42 UTC · **Answers:** — · **Concerns:** 178-DRV-0154, 178-DRV-0155, 178-MOB-0024 · **Answer wanted:** yes

**Ready:** `claude/178-DRV-0154-a733-npu-first-job` 65283867d

The commits after a8151605c, which landed in the round of 2026-12-17 02:58 UTC, with origin/main (9c02aa0a3) merged in:

- **abf3a6b07, 6a0dd8a3c, 5bad9d39b (code, `a733_npu/` and its host tests):**
  - int16 activations on the NN cores;
  - `job::widen_biases`: the six-byte biases an int16 job reads;
  - `job::coefficients_wide`: a stream of 16-bit weights with the header's `bit16` flag, one value a weight;
  - the board check's int16 probes and the int16 affine;
  - the host model core: int16 data and six-byte biases, and a stream it does not know hangs its job.
  - 6a0dd8a3c's encoder of two bytes a weight is replaced by 5bad9d39b's, after the thirteenth board run hung on it in every byte order.
- **2e56c6c27, c9dbd0be3, 851a35974 (text):** the twelfth to fourteenth board runs in issue 178-DRV-0154 and `hwdocs/vip9000nanodi.md`.

**On the board** (Orange Pi 4 Pro, warm reboot, polled, MMU off; evidence for that board and configuration only, MC-12.1):

- int16 activations with 8-bit weights: the affine came back 3072/3072 against its simulation and 0.00250 from float64, against the declared bound of 0.01 (boots 13 and 14).
- The six-byte biases came back exact.
- **16-bit weights do not work yet:** every stream with the `bit16` flag set hung the core until the deadline reset it. That includes the plain 8-bit stream with only the flag set. `coefficients_wide` is the encoder the probes use, not a working path.

**The probe code is bench-only in effect.**

- It sits in the service's board check (`a733_npu/src/first.rs`), which runs only with the `test` argument.
- Neither main nor this branch builds the service into an image or starts it.
- The build entry, init's start with `test` and the bench client are on `claude/205-MOB-0023-a733-npu-bench-1216` only, and are not in this request.
- No ABI or IDL change: `npu.wit` 1.0 is unchanged.

**Tested** (65283867d, the branch with main merged):

- `scripts/host_tests.sh --part files` ends with exit 0, every test result ok. As before, `tests/runtime.rs` was left out because it needs an x86 build here; the gate runs it.
- Among the results: `a733_npu_first` 10, `a733_npu_job` 13 (Mesa's golden bytes, the one-value stream against the 8-bit coder, a decoder reading 9–15-bit weights back), `a733_npu_serve` 6, `a733_npu_fe` 10, `a733_npu` 8, `idl_fuzz` 3.
- `cargo check` of `a733_npu` for `aarch64-unknown-none-softfloat`: no warnings.
- The crates part was not run here, since the branch changes no crate it builds.
