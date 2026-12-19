# 264-LBD-0002 — Ladybird Milestone 5.2: `LibGfx`, `LibWeb` and `HeadlessWebView` painting HTML/CSS/JS pages to PNG

**Type:** task · **Owner:** `LBD` / Antigravity · **Priority:** P1 · **Status:** in progress (2026-12-19) · **Blocked by:** [650-DEV-0018](650-DEV-0018-posix-abi54-threads-mmap-helpers.md) (for final ABI-54 large-ELF link & QEMU verification) · **Roadmap:** track G / [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) · **Constitution:** MC-3.1, MC-3.3, MC-11.1, MC-11.8, MC-12.1, MC-12.2, MC-12.3

## Problem

Milestone 5.1 ([264-LBD-0001](../issues-done/264-LBD-0001-ladybird-foundation-and-js-shell.done)) established the pinned Ladybird `f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca` fetch/patch pipeline, `AK`, `LibCore`, `LibThreading`, `LibGC` (`libgc_rust`), `LibUnicode` (`ports/icu`), and `LibJS` (`libjs_rust` `flapc` ahead-of-time interpreter) running `js.elf` and `test262-runner.elf` on MIND Core (`x86_64` and `aarch64`), keeping zero C or C++ in OS directories.

Milestone 5.2 of [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) requires bringing up Ladybird's web rendering engine (`LibGfx`, `LibImageDecoders`, `LibCompress`, `LibCrypto`/`LibTLS` over `ports/openssl`, `LibTextCodec`, `LibSyntax`, `LibURL`, `LibHTTP`, `LibRequests`, `LibIPC`, `LibXML`, `LibWasm`, `LibCompositing`, `Services/Compositor` `DisplayListPlayerSkia` over `ports/skia`, `LibWeb` HTML/CSS/layout/DOM/painting/JS bindings, and `HeadlessWebView` / `headless-browser.elf`) for `x86_64-unknown-mind` and `aarch64-unknown-mind` on ABI 54, painting real HTML + CSS + DOM-scripted pages cleanly into verified `.png` images on MIND Core in QEMU while exposing a capability-clean C embedding API (`ports/ladybird/mind_webview_embed.h`) for Milestone 5.3/5.4's `wm` UI, `webcontent.elf`, `imagedecoder.elf`, and `requestserver.elf`.

## Plan

1. **Extend `ports/skia/` (`libskia.a` `#![no_std]` Rust CPU rasterizer + C++23 Skia 148 headers):**
   - Add pixel-wrapped surfaces (`SkSurfaces::WrapPixels`), `SkImageInfo`/`SkPixmap`/`SkBitmap` conversion helpers, glyph outline & FreeType/HarfBuzz-compatible `SkTypeface`/`SkFont`/`SkTextBlob` glyph path & bitmap rendering (plus a memory-backed scalable outline fallback font requiring zero filesystem capability in isolated `webcontent.elf`), rounded-rect/clip-path/dash/gradient/color-filter/blur/image-filter hooks consumed by Ladybird's `DisplayListPlayerSkia`, `FontSkia`, `Canvas2DCommandPlayer`, and `BitmapExport`.
2. **Cross-compile Ladybird's rendering stack & embedding libraries (`ports/ladybird/`):**
   - Generate Ladybird's WebIDL C++/Rust bindings, CSS properties/keywords/enums/descriptors/units/media-features/stylesheets, HTML named character references, and `.ipc` endpoint headers from the unpacked snapshot in `ports/target/ladybird-src/`.
   - Cross-compile Ladybird's Rust crates (`libipc_rust`, `libcompress_rust`, `libcrypto_rust`, `liburl_rust`, `libtextcodec_rust`, `libhttp_rust`, `libdns_rust`, `libxml_rust`, `libgfx_rust`, `libimagedecoders_rust`, `libcompositing_rust`, `compositor_core`, `libwasm_*`, `libweb_content_blocker_rust`, `libweb_bindings_rust` + `libweb_rust`) for `x86_64-unknown-mind-std` and `aarch64-unknown-mind-std` (`-Z build-std`, JIT disabled).
   - Cross-compile `LibIPC`, `LibCompress`, `LibCrypto`, `LibFileSystem`, `LibRegex`, `LibSyntax`, `LibTextCodec`, `LibURL`, `LibHTTP`, `LibDNS`, `LibXML`, `LibGfx` (PNG/JPEG/WebP/WOFF/WOFF2/HarfBuzz/FreeType), `LibImageDecoders`, `LibImageDecoderClient`, `LibWasm`, `LibAudio`/`LibMedia` minimal stubs, `LibCompositing`, `Services/Compositor` (`DisplayListPlayerSkia` CPU rasterization), `LibWeb`, and `LibWebView` (`HeadlessWebView`), producing:
     - `libladybird_mind_imagedecoder.a` (lightweight isolated PNG/JPEG/WebP/GIF/BMP image decoding archive for `imagedecoder.elf`),
     - `libladybird_mind_engine.a` + `ports/ladybird/mind_webview_embed.h` (clean `extern "C"` render, input, external resource-fetch callback, external image-decode callback, memory font registration, BGRA32/RGBA32 framebuffer, and PNG export surface for `webcontent.elf` with zero ambient network or filesystem authority `MC-3.1`),
     - `headless-browser.elf` (Milestone 5.2 CLI headless renderer on ABI 54 with `MINDREQ1` `PT_NOTE` `.mind_request`).
3. **Verification & boundary enforcement (`x86_64` & `aarch64` QEMU + host tests):**
   - Merge `650-DEV-0018` (`agy/650-DEV-0018-posix-abi54-threads-mmap-helpers`), link `headless-browser.elf` (> 8 MiB piecewise ELF loading, `PT_TLS`, `pthread`, CoW `mmap`) for `x86_64` and `aarch64`, and validate with `ports/toolchain/check_elf.py` and `tests/ports_boundary_host.rs` (zero C/C++ in OS directories, zero upstream Ladybird source files committed).
   - Verify in QEMU (`tests/qemu_smoke.py --suites ladybird` / `ladybird_headless`) on both `x86_64` and `aarch64` by booting MIND Core, rendering multi-region HTML + CSS (flexbox/grid, backgrounds, borders, typography, SVG/canvas) + DOM JavaScript pages via `headless-browser.elf` to `.png` files, pulling and decoding the PNG bytes on the host, and asserting exact dimensions, valid PNG signatures/CRCs, distinct layout color regions, non-blank glyph rendering, and DOM-scripted visual state changes (`MC-12.1`, `MC-12.2`).

## Acceptance criteria

- `tests/ports_boundary_host.rs` passes: zero C/C++ files in OS directories, zero upstream Ladybird sources in git, and `02_build.sh` / `scripts/build_aarch64.sh` remain pure Rust.
- `ports/ladybird/build.sh` builds `js.elf`, `test262-runner.elf`, `headless-browser.elf`, `libladybird_mind_engine.a`, and `libladybird_mind_imagedecoder.a` for `x86_64` and `aarch64`, all ELFs passing `ports/toolchain/check_elf.py`.
- QEMU Milestone 5.2 suite passes on both `x86_64` and `aarch64`: `headless-browser.elf` renders HTML + CSS + DOM JS pages into valid `.png` files whose decoded pixels match expected layout geometry, color regions, text glyphs, and scripted DOM mutations (`MC-12.1`, `MC-12.2`), with zero user faults and full kernel heap reclamation.
- `docs/ports/ladybird/README.md` documents verified Milestone 5.2 scope and configuration honestly (`MC-12.1`, `MC-12.3`).

## Related

[264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [264-LBD-0001](../issues-done/264-LBD-0001-ladybird-foundation-and-js-shell.done), [650-DEV-0017](../issues-done/650-DEV-0017-sysroot-skia-cpu-and-rust-build-std.done), [650-DEV-0018](650-DEV-0018-posix-abi54-threads-mmap-helpers.md), [264-KRN-0357](../issues-done/264-KRN-0357-more-mappings-private-file-mappings-and-protections.done), [264-KRN-0358](../issues-done/264-KRN-0358-a-packages-own-helper-programs.done).
