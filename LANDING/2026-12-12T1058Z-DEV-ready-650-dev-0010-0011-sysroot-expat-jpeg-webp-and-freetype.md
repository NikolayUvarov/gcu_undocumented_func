# Ready: sysroot `expat`, `libjpeg`, `libwebp` and `freetype` ports (`650-DEV-0010`, `650-DEV-0011`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 10:58 UTC · **Concerns:** 650-DEV-0010, 650-DEV-0011, 650

**Ready:** `agy/650-DEV-0010-sysroot-expat-image-and-freetype` 59e9d4e8afcb3f61a251f6fad1c2f50136b45f6c

Closes `650-DEV-0010` (`issues-done/650-DEV-0010-sysroot-expat-jpeg-and-webp.done`) and `650-DEV-0011` (`issues-done/650-DEV-0011-sysroot-freetype-font-engine.done`), advancing [650](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/650-building-on-the-target.md) stage 3 sysroot libraries in `ports/`, stacked cleanly on `agy/650-DEV-0008-mgit-ssh-and-sysroot-libs` (`e3c08cd4b`) with `02_build.sh`, `libmind/src/lib.rs`, and `THIRD_PARTY.md` untouched.

- **XML & raster image codecs (`650-DEV-0010`, `ports/expat/`, `ports/libjpeg/`, `ports/libwebp/`):**
  - First-party `#![no_std]` + `alloc` Rust `staticlib`s with `#![forbid(unsafe_code)]` codecs forwarding `GlobalAlloc` to `libmind_posix.a`: Expat 2.6.3 streaming XML 1.0 + Namespaces SAX parser with entity-amplification defence (`EXPAT::EXPAT`), IJG `libjpeg` 8.0 baseline (`SOF0`) & multi-scan progressive (`SOF2`) DCT encoder/decoder with `<setjmp.h>` error recovery (`JPEG::JPEG`), and `libwebp` 1.4.0 lossless `VP8L` & lossy intra `VP8` codec (`WebP::webp`).
- **TrueType / OpenType / WOFF1 font engine (`650-DEV-0011`, `ports/freetype/`):**
  - First-party `#![no_std]` + `alloc` Rust FreeType 2.13.3 C ABI (`Freetype::Freetype`) with `#![forbid(unsafe_code)]` `sfnt` `.ttf`/`.ttc`/WOFF1 parser (`cmap` 0/4/12, simple & compound `glyf`, `kern`) and 26.6 analytic signed-area anti-aliased (`FT_PIXEL_MODE_GRAY`) & monochrome (`FT_PIXEL_MODE_MONO`) rasterizer.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` (1/1 PASS — zero C/C++/headers outside `ports/`, zero `ladybird` references), `tests/posix_host.rs` (1/1 PASS), `./ports/toolchain/build_sysroot.sh --all`;
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites posix`) and QEMU `aarch64` (`--arch aarch64 --suites posix`): **ALL PASS** on both architectures (`CMAKE_CODECS_FONT PASS`, `CMAKE_GUEST_SMOKE PASS`, zero faults, exact kernel heap reclamation).
