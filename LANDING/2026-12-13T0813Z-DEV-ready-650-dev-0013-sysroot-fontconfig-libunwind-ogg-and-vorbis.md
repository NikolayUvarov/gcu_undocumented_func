# Ready: sysroot `fontconfig`, `libunwind`, `libogg` and `libvorbis` ports (`650-DEV-0013`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-13 08:13 UTC · **Concerns:** 650-DEV-0013, 650

**Ready:** `agy/650-DEV-0013-sysroot-fontconfig-unwind-and-audio` ae6f8ced5838dee0e803793d9c2fa10ed3c19435

Closes `650-DEV-0013` (`issues-done/650-DEV-0013-sysroot-fontconfig-unwind-and-audio.done`), stacked linearly on `agy/650-DEV-0012-sysroot-harfbuzz-and-icu` (`63f18654de2a`) with `02_build.sh`, `libmind/src/lib.rs`, and `THIRD_PARTY.md` untouched, and sharing one `ports/target/sysroot-cargo` `build-std` cache across all 13 sysroot libraries (~10x faster cold sysroot builds in gate runs).

- **`ports/fontconfig/` (`libfontconfig.a`, `Fontconfig::Fontconfig`):**
  - First-party `#![no_std]` + `alloc` Rust `staticlib` (`#![forbid(unsafe_code)]` core) implementing Fontconfig 2.15.0 C ABI over `ports/expat` (`<dir>`, `<alias>`/`<prefer>`/`<accept>`/`<default>`, `<match target="pattern|font|scan">`) and `ports/freetype` (`FcFontMatch`, `FcFontSort`, `FcFontList`, `FcFreeTypeCharIndex`/`CharSet`).
- **`ports/libunwind/` (`libunwind.a`, `libunwind::unwind`):**
  - First-party `#![no_std]` Rust Itanium C++ ABI Level-1 unwind (`_Unwind_Backtrace`, `_Unwind_GetIP`/`GetGR`/`GetCFA`, deterministic `-fno-exceptions` termination) and `<libunwind.h>` local cursor (`unw_getcontext`, `unw_init_local`, `unw_step`) walking monotonic frame pointers bounded strictly within `[sp, __mind_posix_stack_top)` on `x86_64` and `aarch64`.
- **`ports/libogg/` & `ports/libvorbis/` (`libogg.a`, `libvorbis.a`, `libvorbisfile.a`, `Ogg::ogg`, `Vorbis::vorbis`, `Vorbis::vorbisfile`):**
  - First-party `#![no_std]` + `alloc` Rust (`#![forbid(unsafe_code)]` core) RFC 3533 Ogg page/packet framing (`0x04C11DB7` CRC-32) and Xiph Vorbis I decoder (codebooks, Floor 0/1, Residue 0/1/2, Mapping 0, `O(N log N)` radix-2 FFT IMDCT, overlap-add PCM synthesis, `ov_open_callbacks`/`ov_read`/`ov_pcm_seek`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` (PASS), `tests/mini_git_host.rs` (8/8 PASS), `tests/posix_host.rs` (PASS, incl. `fake_clang14_cxx.sh` `-std=gnu++2b` regression check), `./02_build.sh` (`x86_64` & `aarch64` PASS);
  - QEMU `x86_64` (`--suites mgit,posix`) and QEMU `aarch64` (`--arch aarch64 --suites mgit,posix`): **ALL PASS** on both architectures (`CMAKE_FC_UNWIND_AUDIO PASS`, zero faults, exact kernel heap reclamation).
