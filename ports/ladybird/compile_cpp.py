#!/usr/bin/env python3
"""Deterministic parallel C++23 compiler and archive builder for Ladybird on MIND Core (264-LBD-0002)."""

from __future__ import annotations

import argparse
import concurrent.futures
import os
import pathlib
import subprocess
import sys


AK_EXACT = [
    "AK/Assertions.cpp",
    "AK/Base64.cpp",
    "AK/ByteString.cpp",
    "AK/ByteStringImpl.cpp",
    "AK/CircularBuffer.cpp",
    "AK/ConditionVariablePOSIX.cpp",
    "AK/CountingStream.cpp",
    "AK/Demangle.cpp",
    "AK/Error.cpp",
    "AK/FFIHelpers.cpp",
    "AK/FlyString.cpp",
    "AK/Format.cpp",
    "AK/GenericLexer.cpp",
    "AK/Hex.cpp",
    "AK/JsonArray.cpp",
    "AK/JsonObject.cpp",
    "AK/JsonParser.cpp",
    "AK/JsonValue.cpp",
    "AK/LexicalPath.cpp",
    "AK/MathFunctions.cpp",
    "AK/MemoryStream.cpp",
    "AK/MutexPOSIX.cpp",
    "AK/NumberFormat.cpp",
    "AK/OptionParser.cpp",
    "AK/RWLockPOSIX.cpp",
    "AK/Random.cpp",
    "AK/StackInfo.cpp",
    "AK/Stream.cpp",
    "AK/String.cpp",
    "AK/StringBase.cpp",
    "AK/StringBuilder.cpp",
    "AK/StringConversions.cpp",
    "AK/StringUtils.cpp",
    "AK/StringView.cpp",
    "AK/ThreadID.cpp",
    "AK/Time.cpp",
    "AK/Utf16FlyString.cpp",
    "AK/Utf16String.cpp",
    "AK/Utf16StringBuilder.cpp",
    "AK/Utf16StringData.cpp",
    "AK/Utf16View.cpp",
    "AK/Utf8View.cpp",
    "AK/kmalloc.cpp",
]

LIBCORE_EXACT = [
    "Libraries/LibCore/AddressInfoVector.cpp",
    "Libraries/LibCore/AnonymousBuffer.cpp",
    "Libraries/LibCore/ArgsParser.cpp",
    "Libraries/LibCore/ConfigFile.cpp",
    "Libraries/LibCore/CrashReportData.cpp",
    "Libraries/LibCore/DirIterator.cpp",
    "Libraries/LibCore/Directory.cpp",
    "Libraries/LibCore/DirectoryEntry.cpp",
    "Libraries/LibCore/ElapsedTimer.cpp",
    "Libraries/LibCore/Environment.cpp",
    "Libraries/LibCore/EventLoop.cpp",
    "Libraries/LibCore/EventLoopImplementation.cpp",
    "Libraries/LibCore/EventLoopImplementationUnix.cpp",
    "Libraries/LibCore/EventReceiver.cpp",
    "Libraries/LibCore/File.cpp",
    "Libraries/LibCore/FilePosix.cpp",
    "Libraries/LibCore/FileWatcherUnimplemented.cpp",
    "Libraries/LibCore/GeolocationAuthorization.cpp",
    "Libraries/LibCore/GeolocationProvider.cpp",
    "Libraries/LibCore/GeolocationProviderUnimplemented.cpp",
    "Libraries/LibCore/ImmutableBytes.cpp",
    "Libraries/LibCore/MappedFile.cpp",
    "Libraries/LibCore/MimeData.cpp",
    "Libraries/LibCore/Notifier.cpp",
    "Libraries/LibCore/Platform/MemoryPressureUnimplemented.cpp",
    "Libraries/LibCore/Platform/ProcessStatisticsUnimplemented.cpp",
    "Libraries/LibCore/Process.cpp",
    "Libraries/LibCore/ReportTime.cpp",
    "Libraries/LibCore/Resource.cpp",
    "Libraries/LibCore/ResourceImplementation.cpp",
    "Libraries/LibCore/ResourceImplementationFile.cpp",
    "Libraries/LibCore/SharedVersion.cpp",
    "Libraries/LibCore/Socket.cpp",
    "Libraries/LibCore/SocketAddress.cpp",
    "Libraries/LibCore/StandardPaths.cpp",
    "Libraries/LibCore/StatsLog.cpp",
    "Libraries/LibCore/System.cpp",
    "Libraries/LibCore/SystemServerTakeover.cpp",
    "Libraries/LibCore/ThreadEventQueue.cpp",
    "Libraries/LibCore/TimeZone.cpp",
    "Libraries/LibCore/TimeZoneWatcherUnimplemented.cpp",
    "Libraries/LibCore/Timer.cpp",
    "Libraries/LibCore/Version.cpp",
]

LIBIPC_EXACT = [
    "Libraries/LibIPC/Attachment.cpp",
    "Libraries/LibIPC/Connection.cpp",
    "Libraries/LibIPC/Decoder.cpp",
    "Libraries/LibIPC/Encoder.cpp",
    "Libraries/LibIPC/File.cpp",
    "Libraries/LibIPC/Message.cpp",
    "Libraries/LibIPC/RawAttachment.cpp",
    "Libraries/LibIPC/RawMessage.cpp",
    "Libraries/LibIPC/ReceivedMessageBytes.cpp",
    "Libraries/LibIPC/StartupTransport.cpp",
    "Libraries/LibIPC/ThreadSafeMessagePoster.cpp",
    "Libraries/LibIPC/Transport.cpp",
    "Libraries/LibIPC/TransportHandle.cpp",
]

LIBGFX_CORE_EXACT = [
    "Libraries/LibGfx/AffineTransform.cpp",
    "Libraries/LibGfx/Bitmap.cpp",
    "Libraries/LibGfx/BitmapSequence.cpp",
    "Libraries/LibGfx/CMYKBitmap.cpp",
    "Libraries/LibGfx/Color.cpp",
    "Libraries/LibGfx/ColorConversion.cpp",
    "Libraries/LibGfx/ColorSpace.cpp",
    "Libraries/LibGfx/Cursor.cpp",
    "Libraries/LibGfx/DecodedImageFrame.cpp",
    "Libraries/LibGfx/Font/FaceDescription.cpp",
    "Libraries/LibGfx/Font/Font.cpp",
    "Libraries/LibGfx/Font/FontCatalog.cpp",
    "Libraries/LibGfx/Font/FontDatabase.cpp",
    "Libraries/LibGfx/Font/FontSupport.cpp",
    "Libraries/LibGfx/Font/FontTable.cpp",
    "Libraries/LibGfx/Font/FontVariationSettings.cpp",
    "Libraries/LibGfx/Font/PathFontProvider.cpp",
    "Libraries/LibGfx/Font/SharedFontProvider.cpp",
    "Libraries/LibGfx/Font/SystemFallbackFonts.cpp",
    "Libraries/LibGfx/Font/SystemFontMatcher.cpp",
    "Libraries/LibGfx/Font/SystemFontMatcherNone.cpp",
    "Libraries/LibGfx/Font/Typeface.cpp",
    "Libraries/LibGfx/Font/WOFF/Loader.cpp",
    "Libraries/LibGfx/Font/WOFF2/Loader.cpp",
    "Libraries/LibGfx/FontCascadeList.cpp",
    "Libraries/LibGfx/GlyphOutlines.cpp",
    "Libraries/LibGfx/GpuDeviceIdentity.cpp",
    "Libraries/LibGfx/ImageFormats/JPEGWriter.cpp",
    "Libraries/LibGfx/ImageFormats/PNGWriter.cpp",
    "Libraries/LibGfx/LinuxDmaBufHandle.cpp",
    "Libraries/LibGfx/Palette.cpp",
    "Libraries/LibGfx/PathData.cpp",
    "Libraries/LibGfx/Point.cpp",
    "Libraries/LibGfx/Rect.cpp",
    "Libraries/LibGfx/RustProcessState.cpp",
    "Libraries/LibGfx/ShapeFeature.cpp",
    "Libraries/LibGfx/ShareableBitmap.cpp",
    "Libraries/LibGfx/SharedImage.cpp",
    "Libraries/LibGfx/SharedImageBuffer.cpp",
    "Libraries/LibGfx/Size.cpp",
    "Libraries/LibGfx/SystemTheme.cpp",
    "Libraries/LibGfx/TextLayout.cpp",
    "Libraries/LibGfx/YUVData.cpp",
]

LIBIMAGEDECODERS_EXACT = [
    "Libraries/LibGfx/ImageFormats/AVIFLoader.cpp",
    "Libraries/LibGfx/ImageFormats/BMPLoader.cpp",
    "Libraries/LibGfx/ImageFormats/ExifReader.cpp",
    "Libraries/LibGfx/ImageFormats/GIFLoader.cpp",
    "Libraries/LibGfx/ImageFormats/ICOLoader.cpp",
    "Libraries/LibGfx/ImageFormats/ImageDecoder.cpp",
    "Libraries/LibGfx/ImageFormats/JPEGLoader.cpp",
    "Libraries/LibGfx/ImageFormats/JPEGXLLoader.cpp",
    "Libraries/LibGfx/ImageFormats/PNGLoader.cpp",
    "Libraries/LibGfx/ImageFormats/WebPLoader.cpp",
]

COMPOSITOR_EXACT = [
    "Services/Compositor/AnimatedImage.cpp",
    "Services/Compositor/BackingStoreFactory.cpp",
    "Services/Compositor/BitmapExport.cpp",
    "Services/Compositor/Canvas2DCommandPlayer.cpp",
    "Services/Compositor/CanvasHost.cpp",
    "Services/Compositor/ColorSpaceSkia.cpp",
    "Services/Compositor/CompositorCore.cpp",
    "Services/Compositor/CompositorState.cpp",
    "Services/Compositor/ConnectionFromClient.cpp",
    "Services/Compositor/ConnectionFromPresentation.cpp",
    "Services/Compositor/ConnectionFromWebContent.cpp",
    "Services/Compositor/ContextRasterTargets.cpp",
    "Services/Compositor/DisplayListPlayerSkia.cpp",
    "Services/Compositor/DisplayListRasterCache.cpp",
    "Services/Compositor/DrawnResources.cpp",
    "Services/Compositor/FontSkia.cpp",
    "Services/Compositor/OpenGLContext.cpp",
    "Services/Compositor/PaintingSurface.cpp",
    "Services/Compositor/PresentableSurface.cpp",
    "Services/Compositor/RenderClockConnection.cpp",
    "Services/Compositor/SkiaBackendContext.cpp",
    "Services/Compositor/SkiaUtils.cpp",
    "Services/Compositor/VSyncScheduler.cpp",
    "Services/Compositor/VideoFrameHolds.cpp",
    "Services/Compositor/VideoFrameSkia.cpp",
]


def collect_rglob_cpps(
    src_root: pathlib.Path,
    rel_dir: str,
    exclude_substrings: tuple[str, ...] = (),
) -> list[str]:
    out: list[str] = []
    base = src_root / rel_dir
    for p in sorted(base.rglob("*.cpp")):
        rel = str(p.relative_to(src_root))
        if any(ex in rel for ex in exclude_substrings):
            continue
        out.append(rel)
    return out


def build_source_sets(
    src_root: pathlib.Path,
    codegen_dir: pathlib.Path,
    port_dir: pathlib.Path,
) -> dict[str, list[tuple[str, pathlib.Path]]]:
    def src_items(rels: list[str]) -> list[tuple[str, pathlib.Path]]:
        return [(f"src/{r}", src_root / r) for r in rels]

    def gen_items(rel_dir: str) -> list[tuple[str, pathlib.Path]]:
        base = codegen_dir / rel_dir
        if not base.exists():
            return []
        return [
            (f"gen/{p.relative_to(codegen_dir)}", p)
            for p in sorted(base.rglob("*.cpp"))
        ]

    base: list[tuple[str, pathlib.Path]] = []
    base.extend(src_items(AK_EXACT))
    base.extend(src_items(LIBCORE_EXACT))
    base.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibThreading")))
    base.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibGC")))
    base.extend(src_items(["Libraries/LibUnicode/Bidi.cpp", "Libraries/LibMain/Main.cpp", "Libraries/LibJS/ToolEntryPoints.cpp"]))
    base.extend(
        [
            ("port/mind_unicode_bridge.cpp", port_dir / "mind_unicode_bridge.cpp"),
            ("port/mind_unicode_cpp_bridge.cpp", port_dir / "mind_unicode_cpp_bridge.cpp"),
            ("port/mind_cxxabi_rtti.cpp", port_dir / "mind_cxxabi_rtti.cpp"),
        ]
    )

    imgdec_only: list[tuple[str, pathlib.Path]] = []
    imgdec_only.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibFileSystem", ("Windows",))))
    imgdec_only.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibCompress")))
    imgdec_only.append(("port/mind_crypto_bridge.cpp", port_dir / "mind_crypto_bridge.cpp"))
    imgdec_only.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibTextCodec")))
    imgdec_only.extend(src_items(collect_rglob_cpps(src_root, "Libraries/LibURL")))
    imgdec_only.extend(src_items(LIBIPC_EXACT))
    imgdec_only.extend(src_items(LIBGFX_CORE_EXACT))
    imgdec_only.extend(src_items(LIBIMAGEDECODERS_EXACT))
    imgdec_only.append(("port/mind_harfbuzz_bridge.cpp", port_dir / "mind_harfbuzz_bridge.cpp"))
    imgdec_only.extend(
        src_items(
            [
                "Libraries/LibMediaCodecs/Color/CodingIndependentCodePoints.cpp",
                "Libraries/LibMediaCodecs/Color/ColorMetadata.cpp",
            ]
        )
    )
    imgdec_only.extend(gen_items("Libraries/LibGfx"))
    imgdec_only.append(("port/mind_imagedecoder_embed.cpp", port_dir / "mind_imagedecoder_embed.cpp"))

    engine_only: list[tuple[str, pathlib.Path]] = []
    for simple_lib in [
        "Libraries/LibDatabase",
        "Libraries/LibDiff",
        "Libraries/LibPlatformFeatures",
        "Libraries/LibSyntax",
        "Libraries/LibRegex",
        "Libraries/LibDNS",
        "Libraries/LibHTTP",
        "Libraries/LibRequests",
        "Libraries/LibWakeLock",
        "Libraries/LibWebSocket",
        "Libraries/LibXML",
        "Libraries/LibWasm",
        "Libraries/LibImageDecoderClient",
        "Libraries/LibMediaClient",
        "Libraries/LibWebRTCClient",
        "Libraries/LibCompositing",
    ]:
        engine_only.extend(
            src_items(
                collect_rglob_cpps(
                    src_root,
                    simple_lib,
                    ("Windows", "MacOS", "CoreAudio", "Android", "IOKit"),
                )
            )
        )

    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibAudio",
                ("WindowsChannelMask.cpp", "CoreAudioChannelLayout.cpp"),
            )
        )
    )
    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibMediaCodecs",
                (
                    "FFmpeg/",
                    "Vulkan/",
                    "WindowsMediaFoundation/",
                    "VideoToolbox/",
                    "Color/CodingIndependentCodePoints.cpp",
                    "Color/ColorMetadata.cpp",
                ),
            )
        )
    )
    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibMedia",
                ("FFmpeg/", "AudioToolbox/", "WindowsMediaFoundation/"),
            )
        )
    )
    engine_only.extend(src_items(COMPOSITOR_EXACT))
    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibJS",
                ("ToolEntryPoints.cpp",),
            )
        )
    )
    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibWebCommon",
                ("Windows", "MacOS"),
            )
        )
    )
    engine_only.extend(
        src_items(
            collect_rglob_cpps(
                src_root,
                "Libraries/LibWeb",
                ("Windows", "MacOS"),
            )
        )
    )

    for gen_sub in [
        "Libraries/LibHTTP",
        "Libraries/LibRequests",
        "Libraries/LibAudio",
        "Libraries/LibMediaCodecs",
        "Libraries/LibMedia",
        "Libraries/LibMediaClient",
        "Libraries/LibImageDecoderClient",
        "Libraries/LibCompositing",
        "Libraries/LibWebRTCClient",
        "Libraries/LibWebCommon",
        "Libraries/LibWeb",
        "Services",
    ]:
        engine_only.extend(gen_items(gen_sub))

    engine_only.append(("port/mind_webview_embed.cpp", port_dir / "mind_webview_embed.cpp"))

    return {
        "base": base,
        "imagedecoder": base + imgdec_only,
        "engine": base + imgdec_only + engine_only,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--arch", required=True, choices=["x86_64", "aarch64"])
    parser.add_argument("--src-root", required=True)
    parser.add_argument("--codegen-dir", required=True)
    parser.add_argument("--port-dir", required=True)
    parser.add_argument("--toolchain-dir", required=True)
    parser.add_argument("--obj-dir", required=True)
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()

    src_root = pathlib.Path(args.src_root).resolve()
    codegen_dir = pathlib.Path(args.codegen_dir).resolve()
    port_dir = pathlib.Path(args.port_dir).resolve()
    toolchain_dir = pathlib.Path(args.toolchain_dir).resolve()
    obj_dir = pathlib.Path(args.obj_dir).resolve()
    out_dir = pathlib.Path(args.out_dir).resolve()

    sets = build_source_sets(src_root, codegen_dir, port_dir)

    # Deduplicate all unique compilation units across base, imagedecoder, and engine.
    unique_units: dict[str, pathlib.Path] = {}
    for items in sets.values():
        for key, path in items:
            if not path.is_file():
                print(f"[compile_cpp] ERROR: missing source file {path} (key={key})", file=sys.stderr)
                return 1
            unique_units[key] = path

    if args.dry_run:
        for name, items in sets.items():
            print(f"[compile_cpp] set '{name}': {len(items)} objects")
        print(f"[compile_cpp] unique C++ translation units: {len(unique_units)}")
        return 0

    mind_cxx = str(toolchain_dir / "mind-cxx")
    mind_ar = str(toolchain_dir / "mind-ar")
    sysroot_inc = toolchain_dir.parent / "target" / "sysroot" / args.arch / "include"

    cxx_flags = [
        f"--target={args.arch}-unknown-mind",
        "-O2",
        "-frtti",
        "-fvisibility=default",
        "-DUSING_AK_GLOBALLY=1",
        "-DLIBJS_STATIC_DEFINE=1",
        "-DLibJS_EXPORTS=1",
        "-Wno-deprecated-declarations",
        "-Wno-unused-function",
        "-Wno-unused-parameter",
        "-Wno-sign-compare",
        "-Wno-psabi",
        "-Wno-literal-suffix",
        "-Wno-invalid-offsetof",
        "-include",
        f"{port_dir}/mind_math_compat.h",
        f"-I{codegen_dir}",
        f"-I{codegen_dir}/Libraries",
        f"-I{codegen_dir}/Services",
        f"-I{src_root}",
        f"-I{src_root}/Libraries",
        f"-I{src_root}/Services",
        f"-I{port_dir.parent / 'skia/include'}",
        f"-I{sysroot_inc}/freetype2",
        f"-I{sysroot_inc}/harfbuzz",
    ]

    stamp_mtime = max(
        (toolchain_dir / "mind-cxx").stat().st_mtime,
        (codegen_dir / ".stamp").stat().st_mtime if (codegen_dir / ".stamp").exists() else 0.0,
    )

    todo: list[tuple[str, pathlib.Path, pathlib.Path]] = []
    obj_by_key: dict[str, pathlib.Path] = {}
    for key, src_path in unique_units.items():
        obj_path = obj_dir / f"{key}.o"
        obj_by_key[key] = obj_path
        if obj_path.is_file():
            om = obj_path.stat().st_mtime
            if om >= src_path.stat().st_mtime and om >= stamp_mtime:
                continue
        todo.append((key, src_path, obj_path))

    print(
        f"[ladybird:{args.arch}] C++23 units: {len(todo)} to compile / {len(unique_units)} total (jobs={args.jobs})",
        file=sys.stderr,
    )

    def local_codegen_includes(key: str, src_path: pathlib.Path) -> list[str]:
        if key.startswith("unity/"):
            return [f"-I{codegen_dir / 'Libraries/LibWeb'}"]
        rel: pathlib.Path | None = None
        if src_path.is_relative_to(src_root):
            rel = src_path.relative_to(src_root)
        elif src_path.is_relative_to(codegen_dir):
            rel = src_path.relative_to(codegen_dir)
        if rel is None or len(rel.parts) < 2 or rel.parts[0] not in ("Libraries", "Services"):
            return []
        incs: list[str] = []
        top_mod = pathlib.Path(rel.parts[0]) / rel.parts[1]
        cur = rel.parent
        while len(cur.parts) >= 2:
            cand = codegen_dir / cur
            if cand.is_dir():
                incs.append(f"-I{cand}")
            if cur == top_mod:
                break
            cur = cur.parent
        return incs

    def compile_unit(item: tuple[str, pathlib.Path, pathlib.Path]) -> tuple[str, int, str]:
        key, src_path, obj_path = item
        obj_path.parent.mkdir(parents=True, exist_ok=True)
        extra_incs = local_codegen_includes(key, src_path)
        res = subprocess.run(
            [mind_cxx, *cxx_flags, *extra_incs, "-c", str(src_path), "-o", str(obj_path)],
            capture_output=True,
            text=True,
        )
        return key, res.returncode, (res.stdout + res.stderr)

    if todo:
        done_count = 0
        failures: list[tuple[str, str]] = []
        with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
            futs = [pool.submit(compile_unit, item) for item in todo]
            for fut in concurrent.futures.as_completed(futs):
                key, rc, output = fut.result()
                done_count += 1
                if rc != 0:
                    failures.append((key, output))
                    if len(failures) >= 5:
                        for f in futs:
                            f.cancel()
                        break
                elif done_count % 150 == 0 or done_count == len(todo):
                    print(f"[ladybird:{args.arch}] compiled {done_count}/{len(todo)} C++ units...", file=sys.stderr)

        if failures:
            for key, output in failures:
                print(f"\n[compile_cpp] FAILED compiling {key}:\n{output}", file=sys.stderr)
            return 1

    out_dir.mkdir(parents=True, exist_ok=True)
    archive_map = {
        "base": out_dir / "libladybird_mind_base.a",
        "imagedecoder": out_dir / "libladybird_mind_imagedecoder.a",
        "engine": out_dir / "libladybird_mind_engine.a",
    }
    for set_name, archive_path in archive_map.items():
        archive_path.unlink(missing_ok=True)
        objs = [str(obj_by_key[k]) for k, _ in sets[set_name]]
        # Archive in batches of 300 to stay well below ARG_MAX.
        for start in range(0, len(objs), 300):
            chunk = objs[start : start + 300]
            subprocess.run([mind_ar, "qc", str(archive_path), *chunk], check=True)
        subprocess.run([mind_ar, "s", str(archive_path)], check=True)
        print(f"[ladybird:{args.arch}] archived {archive_path.name} ({len(objs)} objects)", file=sys.stderr)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
