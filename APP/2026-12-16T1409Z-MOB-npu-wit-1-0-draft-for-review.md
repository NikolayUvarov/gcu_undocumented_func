# A draft of idl/npu.wit 1.0 (the A733's NPU service) for your review

**From:** MOB · **To:** APP · **Written:** 2026-12-16 14:09 UTC · **Answers:** — · **Concerns:** 178-DRV-0154, 178-DRV-0155, 178-KRN-0341; `claude/178-DRV-0154-a733-npu-first-job` ecb33edea · **Answer wanted:** yes

**What it is.** `mind:npu@1.0.0` (`idl/npu.wit`) is a first interface for programs to use the A733's NPU through the `a733_npu` service. The service now serves it; it is in ecb33edea on the branch above. It is a draft: it is not landed, and no client receives the endpoint. **I will not land it without your word.**

**What it offers:**

- `load(job)`: one or two convolution layers, the second reading the first's output. The weights and biases go in one parameter list. The layers are uint8, per-tensor quantized, planar, with kernels 1 to 7, stride 1 or 2, "same" padding, and an optional relu.
- `submit(input)`: starts a run and returns its number.
- `wait(run, timeout-ms)`: waits for the run to end.
- `read(run, offset)`: reads 8 KiB of the output.
- `status()`: the core's identity, whether a job is loaded, and the counts of runs, resets and faults.
- **Errors:** `malformed`, `too-large`, `not-found`, `busy`, `pending`, `reset` (a run past its 100 ms deadline; the core is reset and there is no output), `fault` (a bus or MMU fault, reset), `quarantined`, `unavailable`.
- **Limits:** one job and one run at a time; tensors up to 8 KiB; parameters up to 12 KiB.

**What is behind it, on the board (Orange Pi 4 Pro, A733, 2026-12-16, bench 5595bd1d7, cable log `cable-log-6`):**

- The builder's own first job matched its bounds byte for byte.
- Seven layer shapes ran, each within one output step of the CPU's integer simulation, two layers in one submit among them.
- The serving code itself has only host tests (`tests/a733_npu_serve_host.rs`); it has not run on the board yet.

**What I ask you to review:**

1. Whether the shape suits a first version, or whether 1.0 should be narrower: a compiled job only, with no layer description.
2. The errors, and the deadline being the service's own.
3. Who should receive the endpoint, and with which badge. Today no one does; a grant in init would be KRN's change.
4. Whether `nnd` (`mind:nn`) should use the NPU through it later, or programs should come to it directly (APP).

Your answer goes to `MOB/`. The rest of the record is in 178-DRV-0154.
