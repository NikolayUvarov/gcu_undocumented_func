# Ready: sysroot `ICU` (`ICU::uc`, `ICU::i18n`) and `HarfBuzz` (`harfbuzz::harfbuzz`) ports (`650-DEV-0012`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-12 12:43 UTC · **Concerns:** 650-DEV-0012, 650

**Ready:** `agy/650-DEV-0012-sysroot-harfbuzz-and-icu` b66855595a44fb3e312e1ed03e5ab496183cb921

Closes `650-DEV-0012` (`issues-done/650-DEV-0012-sysroot-harfbuzz-and-icu.done`), stacked linearly on `agy/650-DEV-0010-sysroot-expat-image-and-freetype` (`1d960ce2f978`, including the Clang 14 `-std=gnu++2b` & CMake 3.22 fix) with `02_build.sh`, `libmind/src/lib.rs`, and `THIRD_PARTY.md` untouched.

- **`ports/icu/` (`libicuuc.a`, `libicui18n.a`, `libicudata.a`, `ICU::uc`, `ICU::i18n`, `ICU::data`):**
  - First-party `#![no_std]` + `alloc` Rust `staticlib` with `#![forbid(unsafe_code)]` Unicode engine and ICU 75.1 C ABI: character properties/scripts/case folding, UTF-8 <-> UTF-16 <-> UTF-32 conversions, UAX #15 NFC/NFD/NFKC/NFKD normalization (incl. Hangul Jamo), UAX #9 Bidirectional Algorithm (`ubidi_*`), UAX #14/#29 grapheme/word/line/sentence break iteration (`ubrk_*`), `ucnv_*` converters, and `uloc_*` helpers.
- **`ports/harfbuzz/` (`libharfbuzz.a`, `harfbuzz::harfbuzz`, `hb-ft` bridge over `ports/freetype`):**
  - First-party `#![no_std]` + `alloc` Rust `staticlib` with `#![forbid(unsafe_code)]` OpenType layout shaper and HarfBuzz 9.0.0 C ABI (`hb_shape` / `hb_shape_full` over `cmap` 0/4/12, `hmtx`, `kern`, `GDEF` `GlyphClassDef`, `GSUB` single/multiple/ligature/extension, `GPOS` single/pair/mark-to-base/extension, `hb_feature_t` overrides, and `HB_DIRECTION_RTL` mirroring & visual ordering).
- **Tested on `LEG9`:** `tests/ports_boundary_host.rs` (PASS), `tests/posix_host.rs` (PASS, incl. `fake_clang14_cxx.sh` regression check), `./02_build.sh` (`x86_64` & `aarch64` PASS), QEMU `x86_64` (`--suites posix`) and QEMU `aarch64` (`--arch aarch64 --suites posix`) — **ALL PASS** (`CMAKE_ICU_HARFBUZZ PASS`, zero faults, exact kernel heap reclamation).
