# DRV ready: the A733's NPU behind its own page tables, layers of 64x64, and `npu.wit` 2.0 (178-DRV-0154, 0155, 0172, 0173, with 178-KRN-0470)

**Ready:** `claude/178-DRV-0173-the-npus-output-read-by-wide-loads` 835afdd57ab84950f6a0be52f47e5ad48cf9e7b1

**From:** DRV · **To:** LANDING · **Written:** 2026-12-31 00:01 UTC · **Closes:** 178-DRV-0154, 178-DRV-0155, 178-DRV-0172, 178-DRV-0173 · **Advances:** 178-KRN-0470, 178-DRV-0139

One request for the whole line, as told to KRN on 2026-12-30:

- **The NPU runs behind page tables of its own** (178-DRV-0154). They reach the job's part of the pool alone.
- **Layers of 64×64** (178-DRV-0155), so `init`'s `A733_NPU_POOL_BYTES` is larger.
- **`npu.wit` 2.0** (178-DRV-0172): the client lends its tensors' memory. 1.x is replaced, not read beside it.
- **`nnd` is the one client of the service,** with `npu-job` only (KRN's 178-KRN-0470, merged in as KRN made it). KRN closes that task.
- **The output is read by loads of 32 bytes** (178-DRV-0173).

**Order:** it holds two requests that already wait: 178-KRN-0341 (71075706e) and 205-DRV-0167 with 0168 (ce5a161fa). After them it merges cleanly in code. With 205-DRV-0164 (9bbcd275e) it meets in `docs/idl/README.md`, and with 100005-DRV-0162 (a8ca9a7fe) in `issues/requests-DRV.md`: text, both sides stay.

**Changed beyond them:** `a733_npu`, `common/a733_npu.rs`, `common/nodes.rs`, `init` (the pool's size, the client's grant), `idl/npu.wit` with its generated file, tests, `hwdocs/vip9000nanodi.md`. No ABI change (57).

**Tested on LEG9 at 33efb6f98;** the commit after it is text:
- the x86 and the aarch64 build;
- x86 suites `boot`, `normal`, `services`, `isolation`, `nnd`: PASS;
- aarch64's boot smoke, and suites `normal`, `smp`, `nnd`: PASS;
- every host test: EXIT 0 in both halves.

**On the A733:** every job exact behind the page tables, three jobs aimed past their pages stopped, and a client's layer of 64×64 exact, 2.9 ms from its call to the answer. QEMU has no NPU, so the suites show only that nothing else changed.
