# Ladybird Port (`ports/ladybird/`)

Ladybird is ported strictly outside MIND Core's own OS code under issue `264`, `264-LBD-0001`, and `264-LBD-0002` (`MC-3.1`, `MC-3.3`, `MC-11.1`, `MC-11.8`, `MC-12.1`, `MC-12.2`, `MC-12.3`).

## Tree Isolation

- Zero C or C++ files exist in any OS directory (`kernel/`, `bootloader/`, `common/`, `libmind/`, services, drivers, applications); `tests/ports_boundary_host.rs` enforces both the pure-Rust OS boundary and the `ports/ladybird/` / `docs/ports/ladybird/` isolation rule.
- `02_build.sh` and `scripts/build_aarch64.sh` remain pure Rust and never invoke `ports/ladybird/`, `mind-cc`, `mind-cxx`, or `mind-cargo`.
- No upstream Ladybird C/C++/Rust source files are committed to git. `ports/ladybird/fetch.py` fetches and verifies by SHA-256 the pinned upstream snapshot (`f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca`, SHA-256 `6c9809766cb480cae4b72b5ac40ea17897ad3c1c86e3b995c5a774fa20cfcac4`, BSD-2-Clause) into an external cache (`${MIND_LADYBIRD_CACHE:-$HOME/.cache/mind-ladybird}`), unpacks into gitignored `ports/target/ladybird-src/`, and applies:
  - `0001-mind-platform-and-memory-bounds.patch` (`AK_OS_MIND`, system allocator, bounded `LibGC` heap region, `Utilities/js.cpp` and `Utilities/test262-runner.cpp` capability notes),
  - `0002-gcc13-deducing-this-compat.patch` (allowing compilation with both Clang 14+ and host GCC 13 cross toolchains),
  - `0003-mind-libweb-and-compositor.patch` (`LibIPC` Rust/C++ transport and in-process `socketpair` descriptor queue, `LibWasm` interpreter-only bounded memory, `LibFileSystem`, `LibCore`, `LibGfx` PNG/JPEG/WebP/GIF decoders over `ports/` sysroot, CPU-only `Services/Compositor` `PaintingSurface` over `ports/skia/`, and `ResourceLoader` capability-clean callback hook).

## What Is Built and Verified (`264-LBD-0001` & `264-LBD-0002` — Milestones 5.1 & 5.2)

`ports/ladybird/build.sh [x86_64|aarch64]` cross-compiles on ABI 54 (`PT_NOTE` `.note.mind.request` `MINDREQ1`, `PT_TLS`, `pthread`, CoW `mmap`, piecewise large-ELF loading):

1. **Milestone 5.1 (`264-LBD-0001`) — `LibJS` Foundation (`ports/target/ladybird/<arch>/`):**
   - `js.elf` — standalone Ladybird `LibJS` shell (`MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 192)`), ahead-of-time `flapc` interpreter (`interpreter.S`, zero runtime JIT pages), `LibGC` (`libgc_rust`), and `ports/icu`-backed `LibUnicode` bridge.
   - `test262-runner.elf` — Ladybird `LibJS` Test262 batch harness runner (`MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 192)`).
2. **Milestone 5.2 (`264-LBD-0002`) — `LibGfx` + `LibWeb` + `Services/Compositor` + `HeadlessWebView`:**
   - **Code generation (`ports/ladybird/codegen.py`):** Generates WebIDL C++ and Rust bindings, CSS property/keyword/enum/descriptor/media-feature/unit tables and user-agent stylesheets, HTML named character references, `.ipc` endpoint and codec sources, TIFF metadata, embedded `SerenitySans-Regular.ttf`, and synced cbindgen `RustFFI.h` headers into `ports/target/ladybird/codegen/`.
   - **Unified Rust staticlibs (`mind-cargo std-staticlib`, `-Z build-std`):** `libladybird_mind_engine_rust.a` (`ak`, `ladybird_allocator`, `libcompositing_rust`, `libcompress_rust`, `libcrypto_rust`, `libdns_rust`, `libgc_rust`, `libgfx_rust`, `libhttp_rust`, `libimagedecoders_rust`, `libipc_rust`, `libjs_rust`, `libregex_rust`, `libtextcodec_rust`, `libunicode_rust`, `liburl_rust`, `libwasm_engine`, `libwebcommon_rust`, `libweb_html_tokenizer`, `libweb_rust`, `libweb_bindings_rust`, `libweb_content_blocker_rust`, `libxml_rust`, `compositor_core`) and `libladybird_mind_imagedecoder_rust.a`.
   - **C++23 rendering & embedding archives (`ports/ladybird/compile_cpp.py`):** `libladybird_mind_engine.a` and `libladybird_mind_imagedecoder.a` covering `AK`, `LibCore`, `LibFileSystem`, `LibIPC`, `LibCompress`, `LibCrypto` (`mind_crypto_bridge.cpp` over `ports/openssl`), `LibDatabase` (`ports/sqlite`), `LibTextCodec`, `LibSyntax`, `LibRegex`, `LibURL`, `LibDNS`, `LibHTTP`, `LibRequests`, `LibWebSocket`, `LibXML`, `LibWasm`, `LibGfx` + HarfBuzz OpenType bridge (`mind_harfbuzz_bridge.cpp` over `ports/harfbuzz` and `ports/skia/`), `LibImageDecoders` (`libpng`, `libjpeg`, `libwebp`, built-in GIF/BMP/ICO/TIFF), `LibCompositing`, `Services/Compositor` (`DisplayListPlayerSkia` CPU rasterizer over `ports/skia/`), `LibWebCommon`, and `LibWeb`.
   - **Capability-clean C embedding ABI (`ports/ladybird/mind_webview_embed.h`):** Exposes `MindWebEngine` (`mind_web_engine_create`, `mind_web_engine_set_resource_loader`, `mind_web_engine_set_image_decoder`, `mind_web_engine_add_font_data`, `mind_web_engine_load_url`, `mind_web_engine_load_html`, `mind_web_engine_eval_js`, mouse/wheel/key input, BGRA32/RGBA32 framebuffer rasterization, PNG encoding, and standalone `mind_web_decode_image_rgba`/`bgra`) so sandboxed `webcontent.elf` and `imagedecoder.elf` processes run without ambient network or filesystem capabilities (`MC-3.1`).
   - **`headless-browser.elf` (`MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 384)`):** CLI headless browser rendering HTML + CSS (flexbox, CSS grid, backgrounds, rounded borders, `SerenitySans` shaped text, inline SVG, 2D `<canvas>`) and DOM JavaScript mutations into `.png` files.

All ELFs pass `ports/toolchain/check_elf.py --arch <arch>` and execute end-to-end on MIND Core in QEMU (`python3 tests/qemu_smoke.py --arch <x86_64|aarch64> --suites ladybird`, 4 CPUs, 1024 MiB RAM), where host tests decode the rendered `.png` bytes, verify chunk CRCs, and assert layout geometry, color regions, glyph pixels, and DOM-scripted visual updates (`MC-12.1`, `MC-12.2`).

## What Is Not Claimed in `264-LBD-0002` (`MC-12.1`, `MC-12.3`)

- **JIT compilation (`LibJS` / `LibWasm`):** Intentionally disabled; both JS (`flapc` `interpreter.S`) and WebAssembly (`LibWasm/Engine` interpreter) execute without writable-to-executable runtime code pages.
- **GPU / OpenGL / Vulkan / WebGL acceleration:** Rendering uses the `#![no_std]` Rust CPU Skia rasterizer (`ports/skia/`) through `Services/Compositor`'s `DisplayListPlayerSkia`; GPU backends and WebGL contexts return unsupported errors cleanly.
- **LGPL FFmpeg, AVIF, and animated WebP mux/demux:** Excluded (`FFmpegAudio*` and `AVIFLoader` return `NotImplemented` errors; static PNG, single-pass JPEG, static VP8/VP8L WebP, GIF87a/89a, BMP, and ICO decode natively).
- **Interactive `wm` GUI window, out-of-process `RequestServer` over MIND `tls`, and `MIND-APP-MANIFEST 2` `.zip` packaging (Milestones 5.3 & 5.4):** Tracked separately under `264-LBD-0003`, consuming `ports/ladybird/mind_webview_embed.h`, `libladybird_mind_engine.a`, and `libladybird_mind_imagedecoder.a`.
