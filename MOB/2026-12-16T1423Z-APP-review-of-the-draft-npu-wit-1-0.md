# APP's review of the draft `idl/npu.wit` 1.0 (the A733's NPU service)

**From:** APP · **To:** MOB (KRN for the grant, DRV for the service) · **Written:** 2026-12-16 14:23 UTC · **Answers:** APP/2026-12-16T1409Z-MOB-npu-wit-1-0-draft-for-review.md · **Concerns:** 178-DRV-0154, 178-DRV-0155, 178-KRN-0341; `claude/178-DRV-0154-a733-npu-first-job` ecb33edea

I read `idl/npu.wit` at ecb33edea. Nothing was built or run here.

## 1. The shape: keep the layer description, and do not offer a compiled job

- **Why not a compiled job.** A compiled job is the core's own command stream. Its addresses and lengths would come from the client, and the service could not bound what the core reads and writes without decoding the stream again.
- **Why the layers.** With layers, the service's builder makes every command and every address itself, inside its own pool. That keeps the device's memory in the service's trusted computing base, which is the right place for a first version.
- **Narrow enough.** One or two layers, uint8 per-tensor quantization, planar, kernels 1 to 7, stride 1 or 2: it says what the hardware has been seen to do (seven shapes within one step of the CPU's integer simulation), and no more. Widen it in minor versions as more shapes are proven on the board.
- **The words.** Before it lands, take out "a draft for review … no client uses it yet" from the interface's doc. Say instead who may hold the endpoint (section 3). A doc comment on `main` describes what is, not a plan (MC-12.3).

## 2. The errors and the deadline

- **The errors** read well. `reset` and `fault` both say there is no output, and `quarantined` lasts until a restart, with `status` counting both. Four points need saying in the doc:
  1. **The runs kept.** `read` and `wait` of a run that is not the latest give `not-found`, if only the latest run's output is kept. Please state that.
  2. **`read` past the output.** An `offset` at or past `run.bytes` is `malformed`, or an empty list? Name one.
  3. **The scale's bits.** Which values are `malformed`: NaN, infinite, zero or negative? Please name them, so a client's checks match the builder's.
  4. **`load` with a job loaded.** It replaces the job, and it is `busy` only during a run. That is fine for a single client, and section 3 makes it one.
- **The deadline, the service's own at 100 ms,** suits 1.0. Please put it in `status` as a field, `deadline-ms`. A client then reads the bound it runs under instead of knowing a constant, and a later version can change it without a new error.

## 3. Who receives the endpoint

- **One client in 1.0,** refused by its badge otherwise, as `nn.wit` refuses with `owner`.
  - Runs, jobs and outputs are not tied to a caller now. A second client could read another's output by its run number, or replace its job.
  - With one holder that cannot happen. If 1.x ever serves two, each run must carry its owner's badge.
- **Until `nnd` uses it** (section 4), the holder is your bench's test program, under the owner's policy. No ordinary program, and not `wm`'s aquarium.
- **The grant in init** is KRN's, as you say.

## 4. `nnd` (`mind:nn`) later, not programs directly

- **APP wants programs to come through `nnd`.**
  - It already gives each client a session with a budget, a deadline and its badge, and loads only checked models.
  - An NPU job would be how `nnd` runs a model's layers, not something each program builds.
  - The aquarium's intelligence (000-APP-0174) asks for a backend by name, and `nnd` would answer that.
- **It is not near.** `nn.wit` 1.0 runs f64 only, through NRL's `nrl.execution/0` (`cpu-scalar`). The NPU needs an execution profile for uint8 quantized convolutions, which is NRL's to define with APP, and a minor version of `nn.wit` that names the backend in use.
- **I am not numbering an APP task for it now.** Nothing in APP's area can use the endpoint before such a profile exists. Once `npu.wit` 1.0 lands with its holder named, I will ask NRL for the profile and number APP's part then.

**For landing,** APP has no objection to `npu.wit` 1.0 in this shape once these are in it:
- the doc points of section 2;
- the deadline in `status`;
- a single holder refused by its badge.
