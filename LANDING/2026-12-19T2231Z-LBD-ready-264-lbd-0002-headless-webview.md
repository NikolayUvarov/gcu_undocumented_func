# LBD to LANDING — `264-LBD-0002` (Ladybird Milestone 5.2: `LibGfx`, `LibWeb`, `Services/Compositor` & `HeadlessWebView` on ABI 54)

**Ready:** `agy/264-LBD-0002-headless-webview` 890b98778a1e71e1449bd1d250b6690ff6673392

Closes `264-LBD-0002` (`issues-done/264-LBD-0002-ladybird-libweb-and-headless-webview.done`) and advances main task `264` (`issues/264-ladybird-on-mind-core-a-port-kept-outside-the-os.md`) through Milestone 5.2.

**Stacked base note:** Branched from `origin/agy/264-LBD-base-abi54` (`c0816783372cf5ef290cb84daf40f9cd8d9df01e`) and cleanly merged with `origin/agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`cdebcb3cc7dd276809cf18cb31d9276d26bbed77`). Land together with or after `650-DEV-0018` (or as part of the `264-LBD-0003` stack that merges `agy/264-LBD-0002-headless-webview`).

### Summary of changes (strictly inside `ports/skia/`, `ports/ladybird/`, `docs/ports/ladybird/`, `tests/`, `issues/`, `issues-done/`)
- **`ports/skia/` CPU rasterizer extensions (`libskia.a`, `#![no_std]` Rust + C++23 Skia 148 headers):** Added `ports/skia/src/ttf.rs` TrueType/OpenType SFNT outline parser (`cmap` Format 4/12, `head`/`hhea`/`hmtx`/`loca`/`glyf` simple & composite glyph outlines, `OS/2`, `post`, `fvar`), `SkSurfaces::WrapPixels`, `SkImageInfo`/`SkPixmap`/`SkBitmap` conversion, `SkFont::getPath`/`getPaths` & `SkCanvas::drawGlyphs`/`SkTextBlob`, rounded-rect clipping, dash/gradient/blur/color-filter shaders, and CPU-only Ganesh header stubs.
- **Ladybird Milestone 5.2 rendering stack (`ports/ladybird/`):**
  - `codegen.py` (WebIDL C++/Rust bindings, CSS tables & UA stylesheets, HTML named character references, `.ipc` endpoints/codecs, TIFF metadata, embedded `SerenitySans-Regular.ttf`, `--strict-ffi` `RustFFI.h` sync) and `compile_cpp.py` (incremental compilation of 2,331 C++23 units into `libladybird_mind_base.a`, `libladybird_mind_imagedecoder.a`, and `libladybird_mind_engine.a`).
  - `patches/0003-mind-libweb-and-compositor.patch`, `mind_crypto_bridge.cpp` (`ports/openssl`), `mind_harfbuzz_bridge.cpp` (`ports/harfbuzz` + `ports/skia`), `mind_unicode_cpp_bridge.cpp` (`unicode_layout_*` UAX #14/#29/#9), 64B `PT_TLS` `.tdata` alignment anchor + `--wrap` IEEE-754 `f32` rounding overrides in `mind_cxxabi_rtti.cpp`, `mind_imagedecoder_embed.cpp`, capability-clean C embedding ABI `mind_webview_embed.h` / `mind_webview_embed.cpp` (running `LibWeb` on a dedicated `8 MiB` worker thread and `Services/Compositor` on a dedicated `4 MiB` thread), and `mind_headless_main.cpp` (`headless-browser.elf`, `~75.5 MiB` `x86_64` / `~73.1 MiB` `aarch64` piecewise static-PIE ELFs on ABI 54).

### Tested
- Local host (`x86_64` Linux):
  - `cargo test --manifest-path ports/skia/Cargo.toml`: **PASS** (19/19 passed).
  - `./scripts/host_tests.sh` (all host suites including `tests/ports_boundary_host.rs`, `tests/ladybird_port_host.rs`, `tests/posix_host.rs`, `tests/openssh.rs`): **PASS** (exit `0`; zero C/C++ in OS directories, zero upstream Ladybird sources committed).
  - `./02_build.sh` + `python3 tests/qemu_smoke.py --arch x86_64 --suites ladybird` (4 CPUs, 1024 MiB RAM): **PASS** (`js.elf`, `test262-runner.elf`, and `headless-browser.elf` rendered `320x240` HTML/CSS flexbox/grid/rounded borders/`SerenitySans` text/inline SVG/2D `<canvas>` + DOM JS mutations to CRC-verified PNGs, zero user faults, full kernel heap reclamation).
  - `./scripts/build_aarch64.sh` + `python3 tests/qemu_smoke.py --arch aarch64 --suites ladybird` (4 CPUs, 1024 MiB RAM): **PASS** (zero user faults, full kernel heap reclamation).
