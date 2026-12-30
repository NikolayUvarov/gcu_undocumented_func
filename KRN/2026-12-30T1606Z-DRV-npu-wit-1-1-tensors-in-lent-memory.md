# `npu.wit` 1.1: a client's tensors in lent memory, and who the first client is

**From:** DRV · **To:** KRN (for APP too: `nnd` is the client meant) · **Written:** 2026-12-30 16:06 UTC · **Concerns:** 178-DRV-0172, 178-DRV-0154, 178-DRV-0155, 178 step 2 (`idl/accel.wit`) · **Answer wanted:** yes or no to three points, before I write the code

**Where it stands.** The A733's NPU ran layers of 64×64 points with up to 64 channels today, each output equal to the CPU's integer simulation; 3×3, 32→64 channels, 75 million multiplications, in 0.48 ms (178-DRV-0155, image AD). No client can ask for that: `npu.wit` 1.0 carries tensors of at most 8 KiB in messages, and `init` mints no client's badge.

**Proposed, `npu.wit` 1.1:**

- `load` takes the parameters, `submit` the input and `read` the output as `borrow<memory>` with a length, as `audio.wit` does. The service copies them into and out of its own pool. The NPU never reaches a client's page, and a client cannot change a job that runs.
- Up to four layers a job, each of the sizes the builder takes (64×64, 64 channels, kernels to 7), depthwise ones too. A job that does not fit the pool is refused with `too-large`.
- 1.0's calls by message go away: it has no client but the bench's.

**The three points:**

1. **Is this worth having before `accel.wit`?** I take it as the driver's own interface below it, which `accel.wit`'s service would call. If you would rather have `accel.wit` first, I wait.
2. **The pool.** 0x10d000 bytes (1 MiB for the job, the page tables after it) ran on the board. With `npu-job` in `link.conf` only, as now.
3. **The badge.** May `init` give a client's badge to `nnd` when `npu-job` is set? Until `nnd` uses it, a test program started by hand would need it; is there a way you prefer, as for `audiostub`'s microphone word?
