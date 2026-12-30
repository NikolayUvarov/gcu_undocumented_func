# 178-DRV-0172 — `npu.wit`: a client's tensors in lent memory

**Type:** feature (`idl/npu.wit`, `a733_npu`) · **Owner:** `DRV` with `KRN` (the accelerator contract, `init`'s pool) · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** — · **Main task:** [178](178-models-on-every-accelerator.md) step 6 · **Roadmap:** A, G, H · **Constitution:** MC-2.4, MC-4, MC-12.4, MC-12.7

## Problem

The NPU runs a 64×64 layer of 32→64 channels exactly in 0.48 ms ([178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md#layers-of-real-size-2026-12-30)), and no client can ask it to:

- `idl/npu.wit` 1.0 carries the input and the output in messages: at most 8192 bytes a tensor, 12288 bytes of parameters, two layers of at most 16 channels. Such a layer reads 128 KiB and writes 256 KiB.
- `init`'s pool holds 64 KiB of a job. The layers above took 1 MiB.
- No program of ours uses the service: `init` mints no client's badge.

## Plan

KRN agreed on 2026-12-30 to the interface before `accel.wit`, to the pool of 0x10d000 bytes and to `nnd` as the client ([178-KRN-0470](178-KRN-0470-nnd-is-the-npus-client.md)).

- **`npu.wit` 2.0, not 1.1:** 1.0's calls go away, so the major version changes (MC-12.4), and a 1.0 client is refused by the version.
- **`describe`, then `load`:** the IDL lets a call carry a record or lent memory, not both. `describe` takes one to four layers, checks every shape and answers the bytes of the parameters, the input and the output. `load`, `submit` and `read` take their bytes from memory lent for the call, as `audio.wit` does.
- **Copied once, then checked:** the weights go into the service's own memory and the job is built from that copy; the input goes straight into the pool, and nothing about it is checked but its length. A client that writes its memory meanwhile changes nothing the service relies on. One that takes it back leaves the service reading zeros (000-KRN-0152).
- **Laid out by size:** a job's coefficients, input and outputs lie one after another in the pool's 1 MiB. At each `load` the core is reset and gets page tables for that job: it reads the job's pages and writes its outputs' alone.
- **A client that goes** without waiting for its run leaves nothing behind: the next call finds the run ended, or resets the core once its deadline has passed. Before, the service answered `busy` for ever, as only `wait` looked at the core.
- First client: a test program, [`tests/npu_stub`](../tests/npu_stub/src/main.rs), in `nnd`'s place on the board (`data/link/nnd.elf`): three jobs of one to four layers compared with the CPU, eleven requests the service must refuse, a run nobody waits for, and the first job again after the service restarts.

## Acceptance criteria

- [x] Model tests (`tests/a733_npu_serve_host.rs`, 12): layers of 64×64 and a job of four layers exact against the integer simulation; lengths and offsets that are not the job's refused; a client that ends in the middle of a job leaves the service ready for the next; the core reaches the loaded job's pages alone. The mapping of the lent memory is `main.rs`'s and is shown on the board only.
- [x] On the A733: a client program's layer of 64×64 exact, with the time from its call to its answer next to the job's own (image AG, below).
- [ ] The aarch64 build and the suites it touches.

## The board, images AF and AG (2026-12-30)

`tests/npu_stub` ran as `nnd.elf` beside `a733_npu` and `init` as this branch has them. Bench commits 0768fdfd9 and 4037abef6; rings AF `3cf47811…` and `76843859…`, AG `e0169d92…` and `f3b7a64b…` (private, on LEG9).

- **AF showed two faults of the client, none of the service.** `init` starts `nnd` a second before `a733_npu`, so the first calls answered `Peer`; and memory lent to be written had no right to grant, so the kernel refused the copy with `Rights`. The client now waits and lends as `libmind::audio` does, and `npu.wit` says both.
- **AG: `TEST COMPLETE: JOBS 3/3, REFUSED AS WRITTEN 12/12, AFTER A RUN NOBODY WAITED FOR PASS`.** 262144, 262144 and 1568 bytes of output, each equal to the CPU's integer simulation.
- **The 64×64 layer of 32→64 channels:** 6.2 ms from the call to the answer, of which the core 0.49 ms and the output's copy out of uncached memory 5.4 ms. The table is in [hwdocs/vip9000nanodi.md](../hwdocs/vip9000nanodi.md). A faster copy is [178-DRV-0173](178-DRV-0173-the-npus-output-read-by-wide-loads.md).
- **`svc restart a733_npu`:** the client's endpoint stayed good, and its first job ran again, exact. On AF free memory was the same byte for byte before the restart and 40 s after it.

## Related

[178-DRV-0154](178-DRV-0154-the-a733s-npu-service.md), [178-DRV-0155](178-DRV-0155-the-a733s-npu-job-builder.md), [178-MOB-0024](178-MOB-0024-a733-npu-native-path.md), 178-KRN-0341
