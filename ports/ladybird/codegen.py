#!/usr/bin/env python3
"""Run Ladybird's pure-Python code generators (WebIDL bindings, CSS/HTML/SVG/MathML tables,
IPC endpoints/codecs, TIFF metadata, Export.h headers, and in-memory SerenitySans-Regular.ttf +
Default.ini embedded resources) into `ports/target/ladybird/codegen/` (`264-LBD-0002`).

Architecture-independent and cached by SHA-256 stamp so repeat invocations complete immediately.
Zero upstream Ladybird source files are committed to git.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys


CODEGEN_VERSION = "264-LBD-0002-v4"

# Exact Rust crate -> (destination_subdir_in_codegen, [generated_files]) table
# matching Meta/CMake/sync_rust_ffi_header.cmake across Ladybird f6c1af9e.
RUST_FFI_SYNC_SPECS: list[tuple[str, str, list[str]]] = [
    (
        "libcompositing_rust",
        "Libraries/LibCompositing",
        [
            "RustFFI.h",
            "TypesRustFFI.h",
            "DisplayList/DisplayListCommandsGenerated.h",
        ],
    ),
    ("libdns_rust", "Libraries/LibDNS", ["RustFFI.h"]),
    ("libgc_rust", "Libraries/LibGC", ["RustFFI.h"]),
    ("libgfx_rust", "Libraries/LibGfx", ["RustFFI.h"]),
    ("libipc_rust", "Libraries/LibIPC", ["RustFFI.h"]),
    ("libimagedecoders_rust", "Libraries/LibImageDecoders", ["RustFFI.h"]),
    (
        "libjs_embedding_headers",
        "Libraries",
        [
            "LibJS/Embedding/ABI.h",
            "LibJS/Embedding/Layout.h",
        ],
    ),
    ("libregex_rust", "Libraries/LibRegex", ["RustFFI.h"]),
    ("libtextcodec_rust", "Libraries/LibTextCodec", ["RustFFI.h"]),
    ("liburl_rust", "Libraries/LibURL", ["RustFFI.h"]),
    ("libunicode_rust", "Libraries/LibUnicode", ["RustFFI.h"]),
    ("libwasm_engine", "Libraries/LibWasm", ["RustFFI.h"]),
    ("libweb_html_tokenizer", "Libraries/LibWeb", ["HTMLTokenizerRustFFI.h"]),
    (
        "libweb_rust",
        "Libraries/LibWeb",
        [
            "HTML/Parser/RustFFI.h",
            "RustFFI.h",
            "WebAudio/RustFFI.h",
            "SVG/ParserRustFFI.h",
            "SelectorRustFFI.h",
            "StyleValueRustFFI.h",
            "ValueParserRustFFI.h",
            "ComputedValuesRustFFI.h",
            "StyleEngineRustFFI.h",
            "StyleEngineStateFactsGenerated.inc",
            "SelectorStateFactsGenerated.inc",
            "Layout/TreeBuilderRustFFI.h",
            "Layout/LayoutRustFFI.h",
            "Compositor/RenderClockRustFFI.h",
            "Animations/RustFFI.h",
        ],
    ),
    ("libweb_content_blocker_rust", "Libraries/LibWeb", ["ContentBlockerRustFFI.h"]),
    ("libwebcommon_rust", "Libraries/LibWebCommon", ["RustFFI.h"]),
    ("libxml_rust", "Libraries/LibXML", ["RustFFI.h"]),
    ("compositor_core", "Services/Compositor", ["CompositorCoreRustFFI.h"]),
]


def sync_rust_ffi_headers(cargo_build_dir: pathlib.Path, out_root: pathlib.Path, strict: bool = False) -> int:
    copied = 0
    for crate_name, dest_rel, rel_headers in RUST_FFI_SYNC_SPECS:
        root_outputs = sorted(cargo_build_dir.glob(f"{crate_name}-*/root-output")) + sorted(
            cargo_build_dir.glob(f"{crate_name}/*/run/root-output")
        )
        for rel_hdr in rel_headers:
            best_src: pathlib.Path | None = None
            best_mtime = -1.0
            for ro in root_outputs:
                out_dir = pathlib.Path(ro.read_text(encoding="utf-8").strip())
                cand = out_dir / rel_hdr
                if cand.is_file():
                    mt = ro.stat().st_mtime
                    if mt >= best_mtime:
                        best_mtime = mt
                        best_src = cand
            if best_src is None:
                if strict:
                    raise RuntimeError(
                        f"Missing generated Rust FFI header '{rel_hdr}' for crate '{crate_name}' in {cargo_build_dir}"
                    )
                continue
            dst = out_root / dest_rel / rel_hdr
            dst.parent.mkdir(parents=True, exist_ok=True)
            if not dst.is_file() or dst.read_bytes() != best_src.read_bytes():
                shutil.copy2(best_src, dst)
            copied += 1
    return copied


def run_py(script: pathlib.Path, args: list[str], cwd: pathlib.Path | None = None) -> None:
    cmd = [sys.executable, "-B", str(script), *args]
    res = subprocess.run(cmd, cwd=str(cwd) if cwd else None, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(
            f"generator {script.name} failed (exit {res.returncode}):\n"
            f"cmd: {' '.join(cmd)}\nstdout:\n{res.stdout}\nstderr:\n{res.stderr}"
        )


def write_if_changed(path: pathlib.Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.is_file() or path.read_text(encoding="utf-8") != text:
        path.write_text(text, encoding="utf-8")


def generate_config_and_export_headers(src_root: pathlib.Path, out_root: pathlib.Path) -> dict[str, str]:
    debug_in = (src_root / "AK" / "Debug.h.in").read_text(encoding="utf-8")
    debug_out = re.sub(r"#\s*cmakedefine01\s+([A-Za-z0-9_]+)", r"#    define \1 0", debug_in)
    write_if_changed(out_root / "AK" / "Debug.h", debug_out)
    write_if_changed(out_root / "AK" / "Backtrace.h", "#pragma once\n")
    write_if_changed(
        out_root / "Libraries" / "LibCore" / "BrowserVersion.h",
        '#pragma once\n'
        '#define BROWSER_VERSION "0.1.0-mind"\n'
        '#define BROWSER_BUILD_CONFIGURATION "Release"\n'
        '#define BROWSER_PRODUCT_NAME "Ladybird"\n'
        '#define BROWSER_RELEASE_STAGE ""\n'
        '#define BROWSER_IS_RELEASE_BUILD true\n'
        '#define BROWSER_IS_FINAL_RELEASE false\n',
    )

    export_macros: dict[str, str] = {}
    for cm in sorted((src_root / "Libraries").glob("*/CMakeLists.txt")):
        lib_dir_name = cm.parent.name
        txt = cm.read_text(encoding="utf-8")
        m = re.search(r"ladybird_lib\(\s*([A-Za-z0-9_]+)\s+([A-Za-z0-9_]+)", txt)
        if not m:
            continue
        lib_name, fs_name = m.group(1), m.group(2)
        macro = f"{fs_name.upper()}_API"
        export_macros[lib_name] = macro
        write_if_changed(
            out_root / "Libraries" / lib_dir_name / "Export.h",
            f"#pragma once\n#define {macro}\n",
        )
    # Ensure LibJS/Export.h is also present (`LibJSObjects` uses `BASE_NAME js`).
    export_macros.setdefault("LibJS", "JS_API")
    write_if_changed(out_root / "Libraries" / "LibJS" / "Export.h", "#pragma once\n#define JS_API\n")
    return export_macros


def generate_embedded_resources(src_root: pathlib.Path, out_root: pathlib.Path) -> None:
    font_bytes = (src_root / "Base" / "res" / "fonts" / "SerenitySans-Regular.ttf").read_bytes()
    theme_bytes = (src_root / "Base" / "res" / "themes" / "Default.ini").read_bytes()

    def fmt_array(name: str, data: bytes) -> str:
        lines = [f"alignas(16) inline constexpr unsigned char {name}[{len(data)}] = {{"]
        for off in range(0, len(data), 24):
            chunk = ", ".join(f"0x{b:02x}" for b in data[off : off + 24])
            lines.append(f"    {chunk},")
        lines.append("};")
        return "\n".join(lines)

    hdr = (
        "#pragma once\n"
        "// Generated from pinned Ladybird tarball Base/res/{fonts/SerenitySans-Regular.ttf,themes/Default.ini}.\n"
        "#include <cstddef>\n\n"
        "namespace MindLadybirdResources {\n\n"
        + fmt_array("SERENITY_SANS_REGULAR_TTF", font_bytes)
        + "\n\n"
        + fmt_array("DEFAULT_THEME_INI", theme_bytes)
        + "\n\n} // namespace MindLadybirdResources\n"
    )
    write_if_changed(out_root / "MindEmbeddedResources.h", hdr)


def generate_ipc_files(
    src_root: pathlib.Path,
    out_root: pathlib.Path,
    export_macros: dict[str, str],
) -> dict[str, list[str]]:
    gen_ipc = src_root / "Meta" / "Generators" / "generate_ipc_definitions.py"
    ipc_cpps_by_owner: dict[str, list[str]] = {}

    cms = sorted(list((src_root / "Libraries").glob("*/CMakeLists.txt")) + list((src_root / "Services").glob("*/CMakeLists.txt")))
    for cm in cms:
        owner_rel = cm.parent.relative_to(src_root).as_posix()
        txt = cm.read_text(encoding="utf-8")
        for m in re.finditer(r"compile_ipc\(([^\)]+)\)", txt):
            tokens = m.group(1).split()
            if len(tokens) < 2:
                continue
            raw_in, raw_out = tokens[0], tokens[1]

            def resolve_src(p: str) -> pathlib.Path:
                p = p.replace("${LADYBIRD_SOURCE_DIR}", str(src_root))
                cand = pathlib.Path(p)
                return cand.resolve() if cand.is_absolute() else (cm.parent / cand).resolve()

            def resolve_out(p: str) -> pathlib.Path:
                p = p.replace("${CMAKE_BINARY_DIR}", str(out_root))
                p = p.replace("${CMAKE_CURRENT_BINARY_DIR}", str(out_root / owner_rel))
                cand = pathlib.Path(p)
                return cand.resolve() if cand.is_absolute() else (out_root / owner_rel / cand).resolve()

            in_path = resolve_src(raw_in)
            out_hdr = resolve_out(raw_out)
            out_cpp = out_hdr.with_suffix(".cpp")
            out_hdr.parent.mkdir(parents=True, exist_ok=True)

            args = [
                "--input", str(in_path),
                "--output", str(out_hdr),
                "--implementation", str(out_cpp),
                "--header-name", out_hdr.name,
            ]
            if owner_rel.startswith("Libraries/Lib"):
                lib_name = owner_rel.split("/")[1]
                macro = export_macros.get(lib_name, "")
                args.extend(["--library", lib_name, f"--export-macro={macro}"])

            run_py(gen_ipc, args)
            ipc_cpps_by_owner.setdefault(owner_rel, []).append(out_cpp.relative_to(out_root).as_posix())

    return ipc_cpps_by_owner


def generate_tiff_and_hsts_and_build_info(src_root: pathlib.Path, out_root: pathlib.Path) -> list[str]:
    extra_cpps: list[str] = []

    tiff_out = out_root / "Libraries" / "LibGfx" / "ImageFormats"
    tiff_out.mkdir(parents=True, exist_ok=True)
    run_py(src_root / "Libraries" / "LibGfx" / "TIFFGenerator.py", ["-o", str(tiff_out)])
    extra_cpps.append("Libraries/LibGfx/ImageFormats/TIFFTagHandler.cpp")

    # Minimal offline HSTS preload table (zero network downloads during build).
    empty_hsts_json = out_root / "empty_hsts_preload.json"
    write_if_changed(empty_hsts_json, '{"entries": []}\n')
    hsts_hdr = out_root / "Libraries" / "LibHTTP" / "HSTSPreloadData.h"
    hsts_cpp = out_root / "Libraries" / "LibHTTP" / "HSTSPreloadData.cpp"
    hsts_hdr.parent.mkdir(parents=True, exist_ok=True)
    run_py(
        src_root / "Meta" / "Generators" / "generate_hsts_preload_data.py",
        ["-h", str(hsts_hdr), "-c", str(hsts_cpp), "-p", str(empty_hsts_json)],
    )
    hsts_cpp_txt = hsts_cpp.read_text(encoding="utf-8").replace(
        "static constexpr char s_hsts_preload_names[] =\n    ;",
        'static constexpr char s_hsts_preload_names[] =\n    "";',
    )
    write_if_changed(hsts_cpp, hsts_cpp_txt)
    # Also place under root in case included without LibHTTP/ prefix.
    write_if_changed(out_root / "HSTSPreloadData.h", hsts_hdr.read_text(encoding="utf-8"))
    extra_cpps.append("Libraries/LibHTTP/HSTSPreloadData.cpp")

    # BuildInformation.h for LibWebView
    write_if_changed(out_root / "CMakeCache.txt", "CMAKE_BUILD_TYPE:STRING=Release\n")
    write_if_changed(out_root / "compile_commands.json", "[]\n")
    build_info_hdr = out_root / "Libraries" / "LibWebView" / "BuildInformation.h"
    build_info_hdr.parent.mkdir(parents=True, exist_ok=True)
    run_py(
        src_root / "Meta" / "Generators" / "generate-build-information.py",
        [
            str(src_root),
            str(out_root),
            str(build_info_hdr),
            "mind-cxx 14.0",
            "--depfile", str(out_root / "BuildInformation.d"),
            "--stamp", str(out_root / "BuildInformation.stamp"),
        ],
    )
    return extra_cpps


def generate_libweb(src_root: pathlib.Path, out_root: pathlib.Path) -> list[str]:
    gen_dir = src_root / "Meta" / "Generators"
    lw_src = src_root / "Libraries" / "LibWeb"
    lw_out = out_root / "Libraries" / "LibWeb"
    lwc_bindings_out = out_root / "Libraries" / "LibWebCommon" / "Bindings"
    lwc_css_out = out_root / "Libraries" / "LibWebCommon" / "CSS"
    (lw_out / "CSS").mkdir(parents=True, exist_ok=True)
    (lw_out / "MathML").mkdir(parents=True, exist_ok=True)
    (lw_out / "SVG").mkdir(parents=True, exist_ok=True)
    (lw_out / "HTML" / "Parser").mkdir(parents=True, exist_ok=True)
    (lw_out / "PictureInPicture").mkdir(parents=True, exist_ok=True)
    (lw_out / "Bindings").mkdir(parents=True, exist_ok=True)
    lwc_bindings_out.mkdir(parents=True, exist_ok=True)
    lwc_css_out.mkdir(parents=True, exist_ok=True)

    libweb_cpps: list[str] = []

    def py_gen(script_name: str, rel_h: str, rel_c: str, extra: list[str]) -> None:
        h = lw_out / rel_h
        c = lw_out / rel_c
        h.parent.mkdir(parents=True, exist_ok=True)
        run_py(gen_dir / script_name, ["-h", str(h), "-c", str(c), *extra])
        libweb_cpps.append((lw_out / rel_c).relative_to(out_root).as_posix())

    def py_hdr(script_name: str, rel_h: str, extra: list[str]) -> None:
        h = lw_out / rel_h
        h.parent.mkdir(parents=True, exist_ok=True)
        run_py(gen_dir / script_name, ["-h", str(h), *extra])

    py_gen("generate_libweb_css_descriptors.py", "CSS/DescriptorID.h", "CSS/DescriptorID.cpp", ["-j", str(lw_src / "CSS/Descriptors.json")])
    py_gen("generate_libweb_css_enums.py", "CSS/Enums.h", "CSS/Enums.cpp", ["-j", str(lw_src / "CSS/Enums.json")])
    py_hdr("generate_libweb_css_media_feature_id.py", "CSS/MediaFeatureID.h", ["-j", str(lw_src / "CSS/MediaFeatures.json")])
    py_gen(
        "generate_libweb_css_property_id.py",
        "CSS/PropertyID.h",
        "CSS/PropertyID.cpp",
        [
            "-j", str(lw_src / "CSS/Properties.json"),
            "-e", str(lw_src / "CSS/Enums.json"),
            "-g", str(lw_src / "CSS/LogicalPropertyGroups.json"),
        ],
    )
    py_hdr("generate_libweb_css_pseudo_class.py", "CSS/PseudoClass.h", ["-j", str(lw_src / "CSS/PseudoClasses.json")])
    py_gen("generate_libweb_css_pseudo_element.py", "CSS/PseudoElement.h", "CSS/PseudoElement.cpp", ["-j", str(lw_src / "CSS/PseudoElements.json")])
    py_hdr("generate_libweb_css_transform_functions.py", "CSS/TransformFunctions.h", ["-j", str(lw_src / "CSS/TransformFunctions.json")])
    py_gen("generate_libweb_css_units.py", "CSS/Units.h", "CSS/Units.cpp", ["-j", str(lw_src / "CSS/Units.json")])
    py_gen("generate_libweb_css_keyword.py", "CSS/Keyword.h", "CSS/Keyword.cpp", ["-j", str(lw_src / "CSS/Keywords.json")])

    # LibWebCommon generated CSS headers and PropertyList.cpp
    run_py(
        gen_dir / "generate_libweb_css_pseudo_element.py",
        ["-h", str(lwc_css_out / "PseudoElement.h"), "--enum-only", "-j", str(lw_src / "CSS/PseudoElements.json")],
    )
    run_py(
        gen_dir / "generate_libweb_css_property_id.py",
        [
            "-h", str(lwc_css_out / "PropertyList.h"),
            "-c", str(lwc_css_out / "PropertyList.cpp"),
            "--property-list",
            "-j", str(lw_src / "CSS/Properties.json"),
            "-e", str(lw_src / "CSS/Enums.json"),
            "-g", str(lw_src / "CSS/LogicalPropertyGroups.json"),
        ],
    )
    libweb_cpps.append((lwc_css_out / "PropertyList.cpp").relative_to(out_root).as_posix())

    gen_idl = lw_out / "CSS" / "GeneratedCSSNumericFactoryMethods.idl"
    run_py(
        gen_dir / "generate_libweb_css_numeric_factory_methods.py",
        ["-i", str(gen_idl), "-j", str(lw_src / "CSS/Units.json")],
    )

    stylesheets = [
        ("CSS/Default.css", "CSS/DefaultStyleSheetSource.cpp", "default_stylesheet_source", "Web::CSS"),
        ("CSS/QuirksMode.css", "CSS/QuirksModeStyleSheetSource.cpp", "quirks_mode_stylesheet_source", "Web::CSS"),
        ("MathML/Default.css", "MathML/MathMLStyleSheetSource.cpp", "mathml_stylesheet_source", "Web::CSS"),
        ("SVG/Default.css", "SVG/SVGStyleSheetSource.cpp", "svg_stylesheet_source", "Web::CSS"),
    ]
    for src_css, out_cpp, var_name, ns in stylesheets:
        dst = lw_out / out_cpp
        dst.parent.mkdir(parents=True, exist_ok=True)
        run_py(
            gen_dir / "embed_as_string.py",
            [str(lw_src / src_css), "-o", str(dst), "-n", var_name, "-s", ns],
        )
        libweb_cpps.append(dst.relative_to(out_root).as_posix())

    py_gen(
        "generate_libweb_html_named_character_references.py",
        "HTML/Parser/NamedCharacterReferences.h",
        "HTML/Parser/NamedCharacterReferences.cpp",
        ["-j", str(lw_src / "HTML/Parser/Entities.json")],
    )

    common_dom_args = [
        "--html-tags", str(lw_src / "HTML/TagNames.h"),
        "--html-attributes", str(lw_src / "HTML/AttributeNames.h"),
        "--svg-tags", str(lw_src / "SVG/TagNames.h"),
        "--svg-attributes", str(lw_src / "SVG/AttributeNames.h"),
    ]
    py_gen(
        "generate_dom_tree.py",
        "HTML/MediaControlsDOM.h",
        "HTML/MediaControlsDOM.cpp",
        ["-i", str(lw_src / "HTML/MediaControls.html"), "-s", "MediaControlsDOM", "-n", "Web::HTML", *common_dom_args],
    )
    py_gen(
        "generate_dom_tree.py",
        "PictureInPicture/PictureInPicturePlayerDOM.h",
        "PictureInPicture/PictureInPicturePlayerDOM.cpp",
        [
            "-i", str(lw_src / "PictureInPicture/PictureInPicturePlayer.html"),
            "-s", "PictureInPicturePlayerDOM",
            "-n", "Web::PictureInPicture",
            *common_dom_args,
        ],
    )

    # Parse idl_files.cmake -> run generate_libweb_bindings.py
    idl_cmake = (lw_src / "idl_files.cmake").read_text(encoding="utf-8")
    parsed_idls: list[str] = []
    seen_idls: set[str] = set()
    for m in re.finditer(r"libweb_js_bindings\(\s*([^\s\)]+)\s*\)", idl_cmake):
        cls = m.group(1)
        basename = pathlib.PurePosixPath(cls).name
        if basename == "GeneratedCSSNumericFactoryMethods":
            idl_path = str(gen_idl)
        else:
            idl_path = str(lw_src / f"{cls}.idl")
        if idl_path not in seen_idls:
            seen_idls.add(idl_path)
            parsed_idls.append(idl_path)

    idl_list_file = lw_out / "all_parsed_idl_files.txt"
    idl_list_file.write_text("\n".join(parsed_idls) + "\n", encoding="utf-8")

    run_py(
        gen_dir / "generate_libweb_bindings.py",
        [
            "-o", "Bindings",
            "--common-output-path", str(lwc_bindings_out),
            "--depfile", str(lw_out / "Bindings" / "LibWebBindings.d"),
            f"@{idl_list_file}",
        ],
        cwd=lw_out,
    )

    for bcpp in sorted((lw_out / "Bindings").glob("*.cpp")):
        libweb_cpps.append(bcpp.relative_to(out_root).as_posix())

    return libweb_cpps


def compute_stamp(src_root: pathlib.Path) -> str:
    h = hashlib.sha256()
    h.update(CODEGEN_VERSION.encode("utf-8"))
    h.update(pathlib.Path(__file__).read_bytes())
    patch_stamp = src_root / ".mind_patch_stamp"
    if patch_stamp.is_file():
        h.update(patch_stamp.read_bytes())
    return h.hexdigest()


def main() -> int:
    port_dir = pathlib.Path(__file__).resolve().parent
    repo_root = port_dir.parent.parent
    default_out = repo_root / "ports" / "target" / "ladybird" / "codegen"

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--src-dir", type=pathlib.Path, required=True)
    parser.add_argument("--out-dir", type=pathlib.Path, default=default_out)
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--print-manifest", action="store_true")
    parser.add_argument(
        "--sync-ffi",
        type=pathlib.Path,
        default=None,
        help="Cargo build script directory (<target>/<profile>/build) to sync *RustFFI*.h headers from",
    )
    parser.add_argument("--strict-ffi", action="store_true", help="Fail if any expected Rust FFI header is missing")
    args = parser.parse_args()

    src_root = args.src_dir.resolve()
    out_root = args.out_dir.resolve()
    stamp_path = out_root / ".mind_codegen_stamp"
    manifest_path = out_root / "codegen_manifest.json"
    want_stamp = compute_stamp(src_root)

    if args.sync_ffi is not None:
        sync_rust_ffi_headers(args.sync_ffi.resolve(), out_root, strict=args.strict_ffi)
        if args.print_manifest and manifest_path.is_file():
            print(manifest_path)
        return 0

    if not args.force and stamp_path.is_file() and manifest_path.is_file() and stamp_path.read_text().strip() == want_stamp:
        if args.print_manifest:
            print(manifest_path)
        return 0

    out_root.mkdir(parents=True, exist_ok=True)
    export_macros = generate_config_and_export_headers(src_root, out_root)
    generate_embedded_resources(src_root, out_root)
    ipc_cpps = generate_ipc_files(src_root, out_root, export_macros)
    extra_cpps = generate_tiff_and_hsts_and_build_info(src_root, out_root)
    libweb_cpps = generate_libweb(src_root, out_root)

    manifest = {
        "codegen_dir": str(out_root),
        "ipc_cpps_by_owner": ipc_cpps,
        "extra_cpps": extra_cpps,
        "libweb_generated_cpps": libweb_cpps,
        "rust_bindings_rs": str(out_root / "Libraries" / "LibWeb" / "Bindings" / "RustBindings.rs"),
    }
    manifest_path.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    stamp_path.write_text(want_stamp + "\n", encoding="utf-8")
    if args.print_manifest:
        print(manifest_path)
    return 0


if __name__ == "__main__":
    sys.exit(main())
