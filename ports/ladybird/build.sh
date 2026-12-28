#!/usr/bin/env bash
# Cross-compile Ladybird's Foundation + Rendering stack (`AK`, `LibCore`, `LibIPC`, `LibGfx`,
# `LibImageDecoders`, `LibURL`, `LibHTTP`, `LibCrypto`, `LibWasm`, `LibJS`, `LibCSS`/`LibWeb`,
# `Services/Compositor`, `MindWebEngine` C embedding ABI, and `headless-browser.elf` + `js.elf` +
# `test262-runner.elf`) for MIND Core (`264-LBD-0001`, `264-LBD-0002`).
#
# Kept strictly outside `02_build.sh` and `scripts/build_aarch64.sh` per issue 264.
#
# Usage:
#   ports/ladybird/build.sh                                   # builds both x86_64 and aarch64
#   ports/ladybird/build.sh x86_64                            # builds x86_64 only
#   ports/ladybird/build.sh aarch64                           # builds aarch64 only
#   ports/ladybird/build.sh --print-engine-ldflags <arch>     # prints ldflags for MindWebEngine
#   ports/ladybird/build.sh --print-imagedecoder-ldflags <arch>
set -euo pipefail

PORT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORTS_DIR="$(cd "${PORT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${PORTS_DIR}/.." && pwd)"
TOOLCHAIN_DIR="${PORTS_DIR}/toolchain"

engine_ldflags_for_arch() {
    local arch="$1"
    local out_dir="${PORTS_DIR}/target/ladybird/${arch}"
    local posix_lib="${MIND_SYSROOT_ROOT:-${PORTS_DIR}/target/sysroot}/${arch}/lib/libmind_posix.a"
    echo "-Wl,--strip-debug -Wl,--allow-multiple-definition -Wl,-u,__mind_tdata_align_anchor -Wl,--wrap=truncf -Wl,--wrap=floorf -Wl,--wrap=ceilf -Wl,--wrap=roundf -Wl,--wrap=rintf -Wl,--wrap=nearbyintf ${out_dir}/libladybird_mind_engine.a -Wl,--whole-archive ${posix_lib} -Wl,--no-whole-archive ${out_dir}/libladybird_mind_engine_rust.a -lskia -lpng16 -ljpeg -lwebp -lwoff2dec -lwoff2common -lbrotlidec -lbrotlicommon -lharfbuzz -lfreetype -lsqlite3 -lexpat -licui18n -licuuc -licudata -lssl -lcrypto -lz"
}

imagedecoder_ldflags_for_arch() {
    local arch="$1"
    local out_dir="${PORTS_DIR}/target/ladybird/${arch}"
    local posix_lib="${MIND_SYSROOT_ROOT:-${PORTS_DIR}/target/sysroot}/${arch}/lib/libmind_posix.a"
    echo "-Wl,--strip-debug -Wl,--allow-multiple-definition -Wl,-u,__mind_tdata_align_anchor -Wl,--wrap=truncf -Wl,--wrap=floorf -Wl,--wrap=ceilf -Wl,--wrap=roundf -Wl,--wrap=rintf -Wl,--wrap=nearbyintf ${out_dir}/libladybird_mind_imagedecoder.a -Wl,--whole-archive ${posix_lib} -Wl,--no-whole-archive ${out_dir}/libladybird_mind_imagedecoder_rust.a -lpng16 -ljpeg -lwebp -lwoff2dec -lwoff2common -lbrotlidec -lbrotlicommon -lharfbuzz -lfreetype -licui18n -licuuc -licudata -lssl -lcrypto -lz"
}

if [[ $# -ge 1 && "$1" == "--print-engine-ldflags" ]]; then
    if [[ $# -ne 2 ]]; then
        echo "usage: $0 --print-engine-ldflags <x86_64|aarch64>" >&2
        exit 2
    fi
    engine_ldflags_for_arch "$2"
    exit 0
fi

if [[ $# -ge 1 && "$1" == "--print-imagedecoder-ldflags" ]]; then
    if [[ $# -ne 2 ]]; then
        echo "usage: $0 --print-imagedecoder-ldflags <x86_64|aarch64>" >&2
        exit 2
    fi
    imagedecoder_ldflags_for_arch "$2"
    exit 0
fi

# shellcheck source=../toolchain/_rust_env.sh
source "${TOOLCHAIN_DIR}/_rust_env.sh"

if [[ $# -eq 0 ]]; then
    ARCHS=("x86_64" "aarch64")
else
    ARCHS=("$@")
fi

JOBS="${MIND_BUILD_JOBS:-${CARGO_BUILD_JOBS:-6}}"
if [[ "${JOBS}" -gt 6 ]]; then
    JOBS=6
fi
export CARGO_BUILD_JOBS="${JOBS}"
export MIND_BUILD_JOBS="${JOBS}"

SRC_ROOT="$(python3 -B "${PORT_DIR}/fetch.py" --print-src-dir)"
STD_SRC_ROOT="$(python3 -B "${TOOLCHAIN_DIR}/prepare_rust_std.py" --print-root)"
CODEGEN_DIR="${PORTS_DIR}/target/ladybird/codegen"

echo "[ladybird] generating WebIDL/CSS/HTML/IPC/TIFF/Font sources into ${CODEGEN_DIR}..." >&2
python3 -B "${PORT_DIR}/codegen.py" --src-dir "${SRC_ROOT}" --out-dir "${CODEGEN_DIR}"

write_if_changed() {
    local dst="$1"
    local tmp="${dst}.tmp.$$"
    cat > "${tmp}"
    if [[ -f "${dst}" ]] && cmp -s "${tmp}" "${dst}"; then
        rm -f "${tmp}"
    else
        mv -f "${tmp}" "${dst}"
    fi
}

write_umbrella_crates() {
    local umb_root="$1"
    local engine_crate="${umb_root}/engine"
    local imgdec_crate="${umb_root}/imgdec"
    mkdir -p "${engine_crate}/src" "${imgdec_crate}/src"

    if [[ ! -f "${SRC_ROOT}/Cargo.lock.upstream" ]]; then
        cp "${SRC_ROOT}/Cargo.lock" "${SRC_ROOT}/Cargo.lock.upstream"
    fi

    write_if_changed "${engine_crate}/Cargo.toml" <<EOF
[package]
name = "mind_ladybird_engine_rust"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["staticlib"]

[dependencies]
ak = { path = "${SRC_ROOT}/AK/Rust" }
ladybird_allocator = { path = "${SRC_ROOT}/Libraries/RustAllocator" }
libcompositing_rust = { path = "${SRC_ROOT}/Libraries/LibCompositing/Rust", default-features = false }
libcompress_rust = { path = "${SRC_ROOT}/Libraries/LibCompress/Rust" }
libcrypto_rust = { path = "${SRC_ROOT}/Libraries/LibCrypto/Rust", default-features = false }
libdns_rust = { path = "${SRC_ROOT}/Libraries/LibDNS/Rust", default-features = false }
libgc_rust = { path = "${SRC_ROOT}/Libraries/LibGC/Rust", default-features = false }
libgfx_rust = { path = "${SRC_ROOT}/Libraries/LibGfx/Rust", default-features = false }
libhttp_rust = { path = "${SRC_ROOT}/Libraries/LibHTTP/Rust" }
libimagedecoders_rust = { path = "${SRC_ROOT}/Libraries/LibImageDecoders/Rust", default-features = false }
libipc_rust = { path = "${SRC_ROOT}/Libraries/LibIPC/Rust", default-features = false, features = ["cpp_transport"] }
libjs_embedding_headers = { path = "${SRC_ROOT}/Libraries/LibJS/Rust/embedding_headers" }
libjs_rust = { path = "${SRC_ROOT}/Libraries/LibJS/Rust", default-features = false }
libregex_rust = { path = "${SRC_ROOT}/Libraries/LibRegex/Rust", default-features = false }
libtextcodec_rust = { path = "${SRC_ROOT}/Libraries/LibTextCodec/Rust", default-features = false }
libunicode_rust = { path = "${SRC_ROOT}/Libraries/LibUnicode/Rust", default-features = false, features = ["idna"] }
liburl_rust = { path = "${SRC_ROOT}/Libraries/LibURL/Rust", default-features = false }
libwasm_engine = { path = "${SRC_ROOT}/Libraries/LibWasm/Engine", default-features = false, features = ["capi"] }
libwebcommon_rust = { path = "${SRC_ROOT}/Libraries/LibWebCommon/Rust", default-features = false }
libweb_html_tokenizer = { path = "${SRC_ROOT}/Libraries/LibWeb/HTML/Parser/Rust" }
libweb_rust = { path = "${SRC_ROOT}/Libraries/LibWeb/Rust", default-features = false }
libweb_bindings_rust = { path = "${SRC_ROOT}/Libraries/LibWeb/Bindings/Rust", default-features = false }
libweb_content_blocker_rust = { path = "${SRC_ROOT}/Libraries/LibWeb/ContentBlocker/Rust", default-features = false }
libxml_rust = { path = "${SRC_ROOT}/Libraries/LibXML/Rust", default-features = false }
compositor_core = { path = "${SRC_ROOT}/Services/Compositor/Rust", default-features = false }

[patch.crates-io]
libc = { path = "${STD_SRC_ROOT}/libc-patch" }
getrandom = { path = "${PORTS_DIR}/rust-std/vendor/getrandom-mind" }
EOF

    write_if_changed "${engine_crate}/src/lib.rs" <<'EOF'
extern crate ak;
extern crate compositor_core;
extern crate ladybird_allocator;
extern crate libcompositing_rust;
extern crate libcompress_rust;
extern crate libcrypto_rust;
extern crate libdns_rust;
extern crate libgc_rust;
extern crate libgfx_rust;
extern crate libhttp_rust;
extern crate libimagedecoders_rust;
extern crate libipc_rust;
extern crate libjs_embedding_headers;
extern crate libjs_rust;
extern crate libregex_rust;
extern crate libtextcodec_rust;
extern crate libunicode_rust;
extern crate liburl_rust;
extern crate libwasm_engine;
extern crate libweb_bindings_rust;
extern crate libweb_content_blocker_rust;
extern crate libweb_html_tokenizer;
extern crate libweb_rust;
extern crate libwebcommon_rust;
extern crate libxml_rust;
EOF
    if [[ ! -f "${engine_crate}/Cargo.lock" ]]; then
        cp "${SRC_ROOT}/Cargo.lock.upstream" "${engine_crate}/Cargo.lock"
    fi

    write_if_changed "${imgdec_crate}/Cargo.toml" <<EOF
[package]
name = "mind_ladybird_imgdec_rust"
version = "0.1.0"
edition = "2024"

[workspace]

[lib]
crate-type = ["staticlib"]

[dependencies]
ak = { path = "${SRC_ROOT}/AK/Rust" }
ladybird_allocator = { path = "${SRC_ROOT}/Libraries/RustAllocator" }
libcompress_rust = { path = "${SRC_ROOT}/Libraries/LibCompress/Rust" }
libgfx_rust = { path = "${SRC_ROOT}/Libraries/LibGfx/Rust", default-features = false }
libimagedecoders_rust = { path = "${SRC_ROOT}/Libraries/LibImageDecoders/Rust", default-features = false }
libipc_rust = { path = "${SRC_ROOT}/Libraries/LibIPC/Rust", default-features = false, features = ["cpp_transport"] }
libunicode_rust = { path = "${SRC_ROOT}/Libraries/LibUnicode/Rust", default-features = false, features = ["idna"] }
liburl_rust = { path = "${SRC_ROOT}/Libraries/LibURL/Rust", default-features = false }
libtextcodec_rust = { path = "${SRC_ROOT}/Libraries/LibTextCodec/Rust", default-features = false }

[patch.crates-io]
libc = { path = "${STD_SRC_ROOT}/libc-patch" }
getrandom = { path = "${PORTS_DIR}/rust-std/vendor/getrandom-mind" }
EOF

    write_if_changed "${imgdec_crate}/src/lib.rs" <<'EOF'
extern crate ak;
extern crate ladybird_allocator;
extern crate libcompress_rust;
extern crate libgfx_rust;
extern crate libimagedecoders_rust;
extern crate libipc_rust;
extern crate libtextcodec_rust;
extern crate libunicode_rust;
extern crate liburl_rust;
EOF
    if [[ ! -f "${imgdec_crate}/Cargo.lock" ]]; then
        cp "${SRC_ROOT}/Cargo.lock.upstream" "${imgdec_crate}/Cargo.lock"
    fi
}

build_arch() {
    local arch="$1"
    case "${arch}" in
        x86_64|aarch64) ;;
        *)
            echo "ladybird build.sh: unsupported arch '${arch}' (expected x86_64 or aarch64)" >&2
            exit 2
            ;;
    esac

    local sysroot_dir="${MIND_SYSROOT_ROOT:-${PORTS_DIR}/target/sysroot}/${arch}"
    local posix_staticlib="${PORTS_DIR}/posix/target/${arch}-unknown-mind/release/libmind_posix.a"
    local skia_needs_refresh=0
    if [[ ! -f "${sysroot_dir}/lib/libskia.a" ]] || [[ -n "$(find "${PORTS_DIR}/skia" -maxdepth 3 \( -name '*.rs' -o -name '*.toml' -o -name '*.h' \) -newer "${sysroot_dir}/lib/libskia.a" -print -quit 2>/dev/null)" ]]; then
        skia_needs_refresh=1
    fi
    if mind_sysroot_needs_rebuild "${posix_staticlib}" "${sysroot_dir}" || [[ "${skia_needs_refresh}" == "1" ]]; then
        "${TOOLCHAIN_DIR}/build_sysroot.sh" "${arch}"
    elif mind_posix_needs_refresh "${posix_staticlib}"; then
        "${TOOLCHAIN_DIR}/build_sysroot.sh" --posix-only "${arch}"
    fi

    local out_dir="${PORTS_DIR}/target/ladybird/${arch}"
    local cargo_out="${out_dir}/cargo"
    local obj_dir="${out_dir}/obj"
    local umb_dir="${out_dir}/umbrella"
    mkdir -p "${out_dir}" "${cargo_out}" "${obj_dir}" "${umb_dir}"
    write_umbrella_crates "${umb_dir}"

    local arch_env_key="${arch}_unknown_mind_std"
    local bindings_rs="${CODEGEN_DIR}/Libraries/LibWeb/Bindings/RustBindings.rs"

    echo "[ladybird:${arch}] building unified Ladybird engine & imagedecoder Rust staticlibs (-Z build-std, jobs=${JOBS})..." >&2
    env \
        "LADYBIRD_LINKS_AK=1" \
        "LIBWEB_RUST_BINDINGS=${bindings_rs}" \
        "CC_${arch_env_key}=${TOOLCHAIN_DIR}/mind-cc" \
        "CFLAGS_${arch_env_key}=--target=${arch}-unknown-mind" \
        "CXX_${arch_env_key}=${TOOLCHAIN_DIR}/mind-cxx" \
        "CXXFLAGS_${arch_env_key}=--target=${arch}-unknown-mind" \
        "AR_${arch_env_key}=${TOOLCHAIN_DIR}/mind-ar" \
        "${TOOLCHAIN_DIR}/mind-cargo" std-staticlib \
            --arch "${arch}" \
            --unlocked \
            --target-dir "${cargo_out}" \
            --manifest-path "${umb_dir}/engine/Cargo.toml" \
            -o "${out_dir}/libladybird_mind_engine_rust.a"

    python3 -B "${PORT_DIR}/codegen.py" \
        --src-dir "${SRC_ROOT}" \
        --out-dir "${CODEGEN_DIR}" \
        --sync-ffi "${cargo_out}/${arch}-unknown-mind-std/release/build" \
        --strict-ffi

    env \
        "LADYBIRD_LINKS_AK=1" \
        "CC_${arch_env_key}=${TOOLCHAIN_DIR}/mind-cc" \
        "CFLAGS_${arch_env_key}=--target=${arch}-unknown-mind" \
        "CXX_${arch_env_key}=${TOOLCHAIN_DIR}/mind-cxx" \
        "CXXFLAGS_${arch_env_key}=--target=${arch}-unknown-mind" \
        "AR_${arch_env_key}=${TOOLCHAIN_DIR}/mind-ar" \
        "${TOOLCHAIN_DIR}/mind-cargo" std-staticlib \
            --arch "${arch}" \
            --unlocked \
            --target-dir "${cargo_out}" \
            --manifest-path "${umb_dir}/imgdec/Cargo.toml" \
            -o "${out_dir}/libladybird_mind_imagedecoder_rust.a"

    echo "[ladybird:${arch}] compiling C++23 archives (base, imagedecoder, engine)..." >&2
    python3 -B "${PORT_DIR}/compile_cpp.py" \
        --arch "${arch}" \
        --src-root "${SRC_ROOT}" \
        --codegen-dir "${CODEGEN_DIR}" \
        --port-dir "${PORT_DIR}" \
        --toolchain-dir "${TOOLCHAIN_DIR}" \
        --obj-dir "${obj_dir}" \
        --out-dir "${out_dir}" \
        --jobs "${JOBS}"

    local tool_cxx_flags=(
        "--target=${arch}-unknown-mind"
        "-O2"
        "-frtti"
        "-fvisibility=default"
        "-DUSING_AK_GLOBALLY=1"
        "-DLIBJS_STATIC_DEFINE=1"
        "-include"
        "${PORT_DIR}/mind_math_compat.h"
        "-I${CODEGEN_DIR}"
        "-I${CODEGEN_DIR}/Libraries"
        "-I${CODEGEN_DIR}/Libraries/LibGC"
        "-I${SRC_ROOT}"
        "-I${SRC_ROOT}/Libraries"
        "-I${PORT_DIR}"
    )

    echo "[ladybird:${arch}] linking js.elf and test262-runner.elf..." >&2
    for tool_pair in "Utilities/js.cpp:js.elf" "Utilities/test262-runner.cpp:test262-runner.elf"; do
        local tool_src="${SRC_ROOT}/${tool_pair%%:*}"
        local tool_bin="${out_dir}/${tool_pair##*:}"
        local tool_obj="${obj_dir}/tool_${tool_pair##*:}.o"
        "${TOOLCHAIN_DIR}/mind-cxx" "${tool_cxx_flags[@]}" -c "${tool_src}" -o "${tool_obj}"
        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -Wl,--strip-debug \
            -Wl,--allow-multiple-definition \
            -Wl,-u,__mind_tdata_align_anchor \
            -Wl,--wrap=truncf -Wl,--wrap=floorf -Wl,--wrap=ceilf -Wl,--wrap=roundf -Wl,--wrap=rintf -Wl,--wrap=nearbyintf \
            "${tool_obj}" \
            "${out_dir}/libladybird_mind_base.a" \
            -Wl,--whole-archive "${sysroot_dir}/lib/libmind_posix.a" -Wl,--no-whole-archive \
            "${out_dir}/libladybird_mind_engine_rust.a" \
            -licui18n -licuuc -licudata -lssl -lcrypto -lz \
            -o "${tool_bin}"
        python3 -B "${TOOLCHAIN_DIR}/check_elf.py" --arch "${arch}" "${tool_bin}"
    done

    echo "[ladybird:${arch}] linking headless-browser.elf..." >&2
    local headless_obj="${obj_dir}/tool_headless_main.o"
    local headless_bin="${out_dir}/headless-browser.elf"
    "${TOOLCHAIN_DIR}/mind-cxx" "${tool_cxx_flags[@]}" -c "${PORT_DIR}/mind_headless_main.cpp" -o "${headless_obj}"
    # shellcheck disable=SC2046
    "${TOOLCHAIN_DIR}/mind-cxx" \
        --target="${arch}-unknown-mind" \
        "${headless_obj}" \
        $(engine_ldflags_for_arch "${arch}") \
        -o "${headless_bin}"
    python3 -B "${TOOLCHAIN_DIR}/check_elf.py" --arch "${arch}" "${headless_bin}"

    if [[ -n "${MIND_REPO_ABI_VERSION:-}" ]]; then
        printf '%s\n' "${MIND_REPO_ABI_VERSION}" > "${out_dir}/.abi_version"
    fi

    echo "[ladybird:${arch}] OK -> js.elf, test262-runner.elf, headless-browser.elf, libladybird_mind_engine.a, libladybird_mind_imagedecoder.a" >&2
}

for arch in "${ARCHS[@]}"; do
    build_arch "${arch}"
done
