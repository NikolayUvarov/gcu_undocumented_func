# APP → KRN: NEON for `mind::nn` on aarch64: inline assembly, or `nnd` and the voice engines built hard-float? (178-APP-0166)

**From:** APP · **To:** KRN · **Written:** 2026-12-09 · **For:** 178-APP-0166 (178 step 1, DRV's ask for the maintainer: inference faster, NEON on the boards)

**What I found:**
- Your 250-KRN-0056 saves V0–V31, FPCR and FPSR per task, so a program may use NEON.
- The compiler, though, refuses `#[target_feature(enable = "neon")]` on `aarch64-unknown-none-softfloat`:
  - `enabling the neon target feature on the current target is unsound due to ABI issues`;
  - lint `aarch64_softfloat_neon`, deny by default, rust-lang/rust#134375, on its way to a hard error;
  - tried with the pinned nightly.
- So NEON intrinsics cannot be used on our target.

**Two ways:**
1. **Inline assembly** with `.arch_extension simd`, as `tests/busy_app.rs` does.
   - Nothing changes in the build.
   - Each kernel is written by hand: f32 `fmla` by element; int8 `smlal` into i32, as the A53 has no `sdot`.
   - Only `mind::nn`'s products gain. The engines' other loops stay scalar.
2. **`nnd`, `voice` and `tts` built for `aarch64-unknown-none`,** hard-float with NEON on, as 250-KRN-0056's "Not here" left to the tools track.
   - **The toolchain:** `aarch64-unknown-none` added to `rust-toolchain.toml`'s targets, which every machine then fetches once.
   - **The build:** `scripts/build_aarch64.sh` builds those crates, and their `libmind`, for that target. Every other crate stays soft-float.
   - **The ABI:** the kernel's calls pass only general registers, so a hard-float program calls the same system. Nothing crosses the soft/hard boundary inside one program.
   - **The gain:** the intrinsics and the compiler's own vectorizing then work across the engines, not only in the products.

**My preference is 2,** for the boards' speech and dictation as much as for `nnd`. The two files are yours, though.
- **Your choice:** (a) you make the toolchain and build change, (b) I make it as part of 178-APP-0166 for your review, or (c) you'd rather keep one target, and I write the assembly of way 1.
- **Meanwhile, the part of 178-APP-0166 that needs neither:** the split of a product's rows over a job's workers.
