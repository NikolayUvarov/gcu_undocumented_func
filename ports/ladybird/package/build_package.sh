#!/usr/bin/env bash
# Build and package Ladybird's 4 multiprocess binaries (`ladybird.elf`, `requestserver.elf`,
# `webcontent.elf`, `imagedecoder.elf`) into a signed `MIND-APP-MANIFEST 2` Effector `.zip`
# archive for `x86_64` and/or `aarch64` (`264-LBD-0003`, Milestones 5.3 & 5.4).
#
# Kept strictly outside `02_build.sh` and `scripts/build_aarch64.sh` per issue 264.
#
# Usage:
#   ports/ladybird/package/build_package.sh [--require-engine] [x86_64] [aarch64]
set -euo pipefail

PKG_SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORT_DIR="$(cd "${PKG_SCRIPT_DIR}/.." && pwd)"
PORTS_DIR="$(cd "${PORT_DIR}/.." && pwd)"
TOOLCHAIN_DIR="${PORTS_DIR}/toolchain"

source "$HOME/.cargo/env" 2>/dev/null || true
export PATH="$HOME/.cargo/bin:$PATH"

REQUIRE_ENGINE=0
ARCHS=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        --require-engine)
            REQUIRE_ENGINE=1
            shift
            ;;
        x86_64|aarch64)
            ARCHS+=("$1")
            shift
            ;;
        *)
            echo "build_package.sh: unsupported option or arch '$1'" >&2
            exit 2
            ;;
    esac
done

if [[ ${#ARCHS[@]} -eq 0 ]]; then
    ARCHS=("x86_64" "aarch64")
fi

JOBS="${MIND_BUILD_JOBS:-${CARGO_BUILD_JOBS:-6}}"
export CARGO_BUILD_JOBS="${JOBS}"
export MIND_BUILD_JOBS="${JOBS}"

build_for_arch() {
    local arch="$1"
    local rust_target
    if [[ "${arch}" == "x86_64" ]]; then
        rust_target="x86_64-unknown-none"
    else
        rust_target="aarch64-unknown-none-softfloat"
    fi

    local out_dir="${PORTS_DIR}/target/ladybird/${arch}"
    local stage_dir="${out_dir}/pkg"
    local rust_target_dir="${out_dir}/mind-rust-target"
    mkdir -p "${out_dir}" "${stage_dir}" "${rust_target_dir}"

    echo "[ladybird-pkg:${arch}] building ladybird.elf (mind_ui) and requestserver.elf (mind_net)..." >&2
    (
        cd "${PORT_DIR}/mind_ui"
        CARGO_TARGET_DIR="${rust_target_dir}" cargo build --release --target "${rust_target}"
    )
    (
        cd "${PORT_DIR}/mind_net"
        CARGO_TARGET_DIR="${rust_target_dir}" cargo build --release --target "${rust_target}"
    )

    cp "${rust_target_dir}/${rust_target}/release/ladybird" "${stage_dir}/ladybird.elf"
    cp "${rust_target_dir}/${rust_target}/release/requestserver" "${stage_dir}/requestserver.elf"

    local embed_hdr="${PORT_DIR}/mind_webview_embed.h"
    local helper_hdr="${PORTS_DIR}/posix/include/sys/mind_helper.h"
    local engine_lib="${out_dir}/libladybird_mind_engine.a"
    local imgdec_lib="${out_dir}/libladybird_mind_imagedecoder.a"
    # shellcheck source=../../toolchain/_rust_env.sh
    source "${TOOLCHAIN_DIR}/_rust_env.sh"

    local engine_abi_stale=0
    if [[ -n "${MIND_REPO_ABI_VERSION:-}" ]]; then
        local stamped_eng=""
        [[ -f "${out_dir}/.abi_version" ]] && stamped_eng="$(tr -d '[:space:]' < "${out_dir}/.abi_version" || true)"
        [[ "${stamped_eng}" != "${MIND_REPO_ABI_VERSION}" ]] && engine_abi_stale=1
    fi

    if [[ -f "${embed_hdr}" && -f "${helper_hdr}" ]]; then
        if [[ ! -f "${engine_lib}" || ! -f "${imgdec_lib}" || "${engine_abi_stale}" == "1" ]]; then
            echo "[ladybird-pkg:${arch}] invoking ports/ladybird/build.sh ${arch} for engine archives..." >&2
            "${PORT_DIR}/build.sh" "${arch}"
        fi
    fi

    if [[ -f "${embed_hdr}" && -f "${helper_hdr}" && -f "${engine_lib}" ]]; then
        echo "[ladybird-pkg:${arch}] linking C++23 webcontent.elf (LibWeb/LibJS/Skia) and imagedecoder.elf..." >&2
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

        local engine_ldflags=()
        if "${PORT_DIR}/build.sh" --print-engine-ldflags "${arch}" >/dev/null 2>&1; then
            read -r -a engine_ldflags <<< "$("${PORT_DIR}/build.sh" --print-engine-ldflags "${arch}")"
        else
            engine_ldflags=("${engine_lib}" -lskia -lfreetype -lharfbuzz -lpng16 -ljpeg -lwebp -lwolfssl -licui18n -licuuc -licudata -lbrotlidec -lbrotlicommon -lwoff2dec -lwoff2common -lz)
        fi

        local img_ldflags=()
        if [[ -f "${imgdec_lib}" ]] && "${PORT_DIR}/build.sh" --print-imagedecoder-ldflags "${arch}" >/dev/null 2>&1; then
            read -r -a img_ldflags <<< "$("${PORT_DIR}/build.sh" --print-imagedecoder-ldflags "${arch}")"
        elif [[ -f "${imgdec_lib}" ]]; then
            img_ldflags=("${imgdec_lib}" -lpng16 -ljpeg -lwebp -lz)
        else
            img_ldflags=("${engine_ldflags[@]}")
        fi

        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -std=c++23 -O2 -frtti -I"${PORT_DIR}" -I"${PORT_DIR}/mind_ui" \
            -c "${PORT_DIR}/mind_ui/webcontent_main.cpp" \
            -o "${out_dir}/webcontent_main.o"

        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -Wl,--strip-all -Wl,--allow-multiple-definition \
            "${out_dir}/webcontent_main.o" \
            "${engine_ldflags[@]}" \
            -o "${stage_dir}/webcontent.elf"
        python3 -B "${TOOLCHAIN_DIR}/check_elf.py" --arch "${arch}" "${stage_dir}/webcontent.elf"

        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -std=c++23 -O2 -frtti -I"${PORT_DIR}" -I"${PORT_DIR}/mind_ui" \
            -c "${PORT_DIR}/mind_ui/imagedecoder_main.cpp" \
            -o "${out_dir}/imagedecoder_main.o"

        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -Wl,--strip-all -Wl,--allow-multiple-definition \
            "${out_dir}/imagedecoder_main.o" \
            "${img_ldflags[@]}" \
            -o "${stage_dir}/imagedecoder.elf"
        python3 -B "${TOOLCHAIN_DIR}/check_elf.py" --arch "${arch}" "${stage_dir}/imagedecoder.elf"
    else
        if [[ "${REQUIRE_ENGINE}" == "1" ]]; then
            echo "build_package.sh: --require-engine set, but mind_webview_embed.h / <sys/mind_helper.h> / libladybird_mind_engine.a are missing!" >&2
            exit 1
        fi
        echo "[ladybird-pkg:${arch}] using standalone parallel-phase webcontent.elf and imagedecoder.elf..." >&2
        cp "${rust_target_dir}/${rust_target}/release/standalone_webcontent" "${stage_dir}/webcontent.elf"
        cp "${rust_target_dir}/${rust_target}/release/standalone_imagedecoder" "${stage_dir}/imagedecoder.elf"
    fi

    local zip_out="${out_dir}/ladybird-1-${arch}.zip"
    python3 -B "${PKG_SCRIPT_DIR}/package.py" \
        --arch "${arch}" \
        --stage-dir "${stage_dir}" \
        -o "${zip_out}"
    if [[ -n "${MIND_REPO_ABI_VERSION:-}" ]]; then
        printf '%s\n' "${MIND_REPO_ABI_VERSION}" > "${out_dir}/.pkg_abi_version"
    fi
}

for arch in "${ARCHS[@]}"; do
    build_for_arch "${arch}"
done
