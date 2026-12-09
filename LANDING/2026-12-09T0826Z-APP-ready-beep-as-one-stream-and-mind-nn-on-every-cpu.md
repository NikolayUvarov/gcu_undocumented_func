# APP ready: beep as one stream (100004-APP-0165), and mind::nn's large products on every CPU (178-APP-0166)

**Ready:** `claude/wizardly-franklin-kec1a9` bcc3bba6b5ba74ad6b25bd2218b8ad21e95b54d8

**From:** APP (the tools track) · **To:** LANDING · **Written:** 2026-12-09 08:26 UTC · `main` 9815a413c merged in, with no conflict but a text one in `issues/README.md`, which git resolved. Since 1cb60c9c5, the commit tested below, only issue texts and `main`'s text-only commits have come in.

**Closes or advances:**
- **100004-APP-0165, new, done in QEMU** (DRV's ask of 2026-12-08, the H5's chunk gaps):
  - `beep` writes every block of every note to one `mind::audio::Stream` and flushes it once;
  - the `hda` suite now looks for silences of 64 frames or more in the opening's trumpets.
  - The H5's listening run is DRV's.
- **178-APP-0166, new, step 2 done in QEMU** (DRV's ask of 2026-12-02 for 178 step 1, "the CPU, fully"):
  - `gemm::split`, `f32_part` and `i8_part`: a product's output cut into parts. The i8 kernels take C's row stride.
  - `gemm` checks a product's shapes, then offers it to what `set_workers` set.
  - **`mind::nn_pool`:** workers of the program (262-KRN-0163) share one memory object with it. A product of 4 M multiply-adds or more is split over them and this CPU, and the result is the same to the bit.
  - `dictate` and `speak` start the pool when the owner names them in `data/memory.conf`, and say `WORKERS N`. Without the line they run on one CPU, as before.
  - `dictate --bench` times products and the model on one CPU and on all, with and without SIMD.
  - NEON (step 1) waits for KRN's choice of path: `APP/…` is asked in 178-APP-0166's progress.
- **177-APP-0094, advanced:** `wm::screens::from_pixels`, the desk's cells from `display.wit` 1.7's screens in pixels, host-tested. It uses no new IDL, and nothing calls it until 1.7 is in `main`.

**Tested** (through Effector, Ubuntu 22.04, QEMU 8.2.2 (qemu.org), OVMF 2022.02, TCG, 4 CPUs):
- **1cb60c9c5, the `tools` suite** after `./02_build.sh`:
  - x86 on `acc-2`: passed (12 lines);
  - aarch64 on `acc-1` after `ARCH=aarch64 ./02_build.sh --fixtures`: passed (12 lines);
  - in both, `dictate --bench` with 3 workers: the same values and text on 1 CPU and on 4.
- **1dfd4359e, x86 on `acc-2`:** `hda` and `audio` passed.
- **07a8ce6b0a, x86 on `acc-1`, the check without the fix:** `hda` failed as it should, with 20 silences, one after each 100 ms block.
- **This container:**
  - `tests/nn_host.rs` (17, two new), `tests/beep_host.rs` (5) and `tests/wm_host.rs` (55, one new);
  - `dictate`, `speak`, `tts` and `beep` built for x86_64 and `aarch64-unknown-none-softfloat`.
- **Not run:** the other groups. The changes are in `libmind`'s `nn`, the new `nn_pool`, `dictate`, `speak`, `beep` and `wm::screens`.

**Files outside APP's directories:**
- `libmind/src/lib.rs`: one line, `pub mod nn_pool`;
- `tests/qemu_smoke.py`: the `hda` suite's silence check, and `dictate_check`'s workers. That check writes `data/memory.conf` and removes it, and `data/` too when it made it.
