#!/usr/bin/env bash
# Cross-compile Ladybird's base layers (AK, LibCore, LibThreading, LibGC + libgc_rust,
# LibUnicode bridge over ports/icu, LibMain, LibJS/Rust libjs_rust) and Milestone 5.1
# standalone tools (`js.elf` and `test262-runner.elf`) for MIND Core (`264-LBD-0001`).
#
# Kept strictly outside `02_build.sh` and `scripts/build_aarch64.sh` per issue 264.
#
# Usage:
#   ports/ladybird/build.sh              # builds both x86_64 and aarch64
#   ports/ladybird/build.sh x86_64       # builds x86_64 only
#   ports/ladybird/build.sh aarch64      # builds aarch64 only
set -euo pipefail

PORT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORTS_DIR="$(cd "${PORT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${PORTS_DIR}/.." && pwd)"
TOOLCHAIN_DIR="${PORTS_DIR}/toolchain"
# shellcheck source=../toolchain/_rust_env.sh
source "${TOOLCHAIN_DIR}/_rust_env.sh"

if [[ $# -eq 0 ]]; then
    ARCHS=("x86_64" "aarch64")
else
    ARCHS=("$@")
fi

JOBS="${MIND_BUILD_JOBS:-${CARGO_BUILD_JOBS:-4}}"
export CARGO_BUILD_JOBS="${JOBS}"
export MIND_BUILD_JOBS="${JOBS}"

SRC_ROOT="$(python3 -B "${PORT_DIR}/fetch.py" --print-src-dir)"
STD_SRC_ROOT="$(python3 -B "${TOOLCHAIN_DIR}/prepare_rust_std.py" --print-root)"

AK_SOURCES=(
    AK/Assertions.cpp
    AK/Base64.cpp
    AK/ByteString.cpp
    AK/ByteStringImpl.cpp
    AK/CircularBuffer.cpp
    AK/ConditionVariablePOSIX.cpp
    AK/CountingStream.cpp
    AK/Demangle.cpp
    AK/Error.cpp
    AK/FFIHelpers.cpp
    AK/FlyString.cpp
    AK/Format.cpp
    AK/GenericLexer.cpp
    AK/Hex.cpp
    AK/JsonArray.cpp
    AK/JsonObject.cpp
    AK/JsonParser.cpp
    AK/JsonValue.cpp
    AK/LexicalPath.cpp
    AK/MathFunctions.cpp
    AK/MemoryStream.cpp
    AK/MutexPOSIX.cpp
    AK/NumberFormat.cpp
    AK/OptionParser.cpp
    AK/RWLockPOSIX.cpp
    AK/Random.cpp
    AK/StackInfo.cpp
    AK/Stream.cpp
    AK/String.cpp
    AK/StringBase.cpp
    AK/StringBuilder.cpp
    AK/StringConversions.cpp
    AK/StringUtils.cpp
    AK/StringView.cpp
    AK/ThreadID.cpp
    AK/Time.cpp
    AK/Utf16FlyString.cpp
    AK/Utf16String.cpp
    AK/Utf16StringBuilder.cpp
    AK/Utf16StringData.cpp
    AK/Utf16View.cpp
    AK/Utf8View.cpp
    AK/kmalloc.cpp
)

LIBCORE_SOURCES=(
    Libraries/LibCore/AddressInfoVector.cpp
    Libraries/LibCore/AnonymousBuffer.cpp
    Libraries/LibCore/DirIterator.cpp
    Libraries/LibCore/Directory.cpp
    Libraries/LibCore/DirectoryEntry.cpp
    Libraries/LibCore/ElapsedTimer.cpp
    Libraries/LibCore/Environment.cpp
    Libraries/LibCore/EventLoop.cpp
    Libraries/LibCore/EventLoopImplementation.cpp
    Libraries/LibCore/EventLoopImplementationUnix.cpp
    Libraries/LibCore/EventReceiver.cpp
    Libraries/LibCore/File.cpp
    Libraries/LibCore/FilePosix.cpp
    Libraries/LibCore/Notifier.cpp
    Libraries/LibCore/StandardPaths.cpp
    Libraries/LibCore/StatsLog.cpp
    Libraries/LibCore/System.cpp
    Libraries/LibCore/ThreadEventQueue.cpp
    Libraries/LibCore/TimeZone.cpp
    Libraries/LibCore/Timer.cpp
    Libraries/LibCore/Version.cpp
)

LIBTHREADING_SOURCES=(
    Libraries/LibThreading/Thread.cpp
    Libraries/LibThreading/ThreadPool.cpp
)

LIBGC_SOURCES=(
    Libraries/LibGC/BlockAllocator.cpp
    Libraries/LibGC/CAPI.cpp
    Libraries/LibGC/Cell.cpp
    Libraries/LibGC/CellAllocator.cpp
    Libraries/LibGC/CrossHeapMember.cpp
    Libraries/LibGC/Heap.cpp
    Libraries/LibGC/HeapBlock.cpp
    Libraries/LibGC/HeapGroup.cpp
    Libraries/LibGC/PrimitiveStorage.cpp
    Libraries/LibGC/Root.cpp
    Libraries/LibGC/RootHashMap.cpp
    Libraries/LibGC/RootHashTable.cpp
    Libraries/LibGC/RootVector.cpp
    Libraries/LibGC/Rootable.cpp
    Libraries/LibGC/Timer.cpp
    Libraries/LibGC/WeakBlock.cpp
    Libraries/LibGC/WeakContainer.cpp
)

EXTRA_SOURCES=(
    Libraries/LibMain/Main.cpp
    Libraries/LibJS/ToolEntryPoints.cpp
)

generate_headers() {
    local gen_inc="$1"
    mkdir -p "${gen_inc}/AK" "${gen_inc}/LibCore" "${gen_inc}/LibGC" "${gen_inc}/LibJS"

    python3 -B - "${SRC_ROOT}/AK/Debug.h.in" "${gen_inc}/AK/Debug.h" <<'PY'
import pathlib, re, sys
src = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
out = re.sub(r"#\s*cmakedefine01\s+([A-Za-z0-9_]+)", r"#    define \1 0", src)
pathlib.Path(sys.argv[2]).write_text(out, encoding="utf-8")
PY

    cat > "${gen_inc}/AK/Backtrace.h" <<'EOF'
#pragma once
EOF

    cat > "${gen_inc}/LibCore/Export.h" <<'EOF'
#pragma once
#define CORE_API
EOF

    cat > "${gen_inc}/LibCore/BrowserVersion.h" <<'EOF'
#pragma once
#define BROWSER_VERSION "0.1.0-mind"
#define BROWSER_BUILD_CONFIGURATION "Release"
#define BROWSER_PRODUCT_NAME "Ladybird"
#define BROWSER_RELEASE_STAGE ""
#define BROWSER_IS_RELEASE_BUILD true
#define BROWSER_IS_FINAL_RELEASE false
EOF

    cat > "${gen_inc}/LibGC/Export.h" <<'EOF'
#pragma once
#define GC_API
EOF

    cat > "${gen_inc}/LibJS/Export.h" <<'EOF'
#pragma once
#define JS_API
EOF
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
    if mind_sysroot_needs_rebuild "${posix_staticlib}" "${sysroot_dir}"; then
        "${TOOLCHAIN_DIR}/build_sysroot.sh" "${arch}"
    elif mind_posix_needs_refresh "${posix_staticlib}"; then
        "${TOOLCHAIN_DIR}/build_sysroot.sh" --posix-only "${arch}"
    fi

    local out_dir="${PORTS_DIR}/target/ladybird/${arch}"
    local cargo_out="${out_dir}/cargo"
    local obj_dir="${out_dir}/obj"
    local gen_inc="${out_dir}/gen-include"
    mkdir -p "${out_dir}" "${cargo_out}" "${obj_dir}"
    generate_headers "${gen_inc}"

    echo "[ladybird:${arch}] building Rust crates libgc_rust and libjs_rust (-Z build-std)..." >&2
    if [[ ! -f "${SRC_ROOT}/Cargo.lock.upstream" ]]; then
        cp "${SRC_ROOT}/Cargo.lock" "${SRC_ROOT}/Cargo.lock.upstream"
    fi
    cp "${SRC_ROOT}/Cargo.lock.upstream" "${SRC_ROOT}/Cargo.lock"
    local arch_env_key="${arch}_unknown_mind_std"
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
            --no-default-features \
            --config "patch.crates-io.libc.path=\"${STD_SRC_ROOT}/libc-patch\"" \
            --config "patch.crates-io.getrandom.path=\"${PORTS_DIR}/rust-std/vendor/getrandom-mind\"" \
            --target-dir "${cargo_out}" \
            --manifest-path "${SRC_ROOT}/Libraries/LibGC/Rust/Cargo.toml" \
            -o "${out_dir}/libgc_rust.a"

    local ffi_hdr
    ffi_hdr="$(find "${cargo_out}/${arch}-unknown-mind-std/release/build" -path '*/libgc_rust*/*' -name 'RustFFI.h' | head -n 1)"
    if [[ -z "${ffi_hdr}" || ! -f "${ffi_hdr}" ]]; then
        echo "ladybird build.sh: RustFFI.h was not generated by libgc_rust build.rs" >&2
        exit 1
    fi
    if [[ ! -f "${gen_inc}/LibGC/RustFFI.h" ]] || ! cmp -s "${ffi_hdr}" "${gen_inc}/LibGC/RustFFI.h"; then
        cp "${ffi_hdr}" "${gen_inc}/LibGC/RustFFI.h"
    fi

    cp "${SRC_ROOT}/Cargo.lock.upstream" "${SRC_ROOT}/Cargo.lock"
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
            --no-default-features \
            --config "patch.crates-io.libc.path=\"${STD_SRC_ROOT}/libc-patch\"" \
            --config "patch.crates-io.getrandom.path=\"${PORTS_DIR}/rust-std/vendor/getrandom-mind\"" \
            --target-dir "${cargo_out}" \
            --manifest-path "${SRC_ROOT}/Libraries/LibJS/Rust/Cargo.toml" \
            -o "${out_dir}/libjs_rust.a"

    echo "[ladybird:${arch}] compiling AK, LibCore, LibThreading, LibGC, LibMain, and Unicode bridge (jobs=${JOBS})..." >&2
    local cxx_flags=(
        "--target=${arch}-unknown-mind"
        "-O2"
        "-frtti"
        "-fvisibility=default"
        "-DUSING_AK_GLOBALLY=1"
        "-Dthread_local="
        "-Wno-deprecated-declarations"
        "-Wno-unused-function"
        "-I${gen_inc}"
        "-I${gen_inc}/LibGC"
        "-I${SRC_ROOT}"
        "-I${SRC_ROOT}/Libraries"
    )

    local all_rel_sources=(
        "${AK_SOURCES[@]}"
        "${LIBCORE_SOURCES[@]}"
        "${LIBTHREADING_SOURCES[@]}"
        "${LIBGC_SOURCES[@]}"
        "${EXTRA_SOURCES[@]}"
    )

    local all_objs=()
    local pids=()
    local running=0

    compile_one() {
        local src_file="$1"
        local obj_file="$2"
        if [[ -f "${obj_file}" && "${obj_file}" -nt "${src_file}" && "${obj_file}" -nt "${gen_inc}/LibGC/RustFFI.h" && "${obj_file}" -nt "${TOOLCHAIN_DIR}/mind-cxx" ]]; then
            return 0
        fi
        mkdir -p "$(dirname "${obj_file}")"
        "${TOOLCHAIN_DIR}/mind-cxx" "${cxx_flags[@]}" -c "${src_file}" -o "${obj_file}"
    }

    for rel in "${all_rel_sources[@]}"; do
        local src_file="${SRC_ROOT}/${rel}"
        local obj_file="${obj_dir}/${rel}.o"
        all_objs+=("${obj_file}")
        compile_one "${src_file}" "${obj_file}" &
        pids+=("$!")
        running=$((running + 1))
        if [[ ${running} -ge ${JOBS} ]]; then
            wait "${pids[0]}"
            pids=("${pids[@]:1}")
            running=$((running - 1))
        fi
    done

    for port_cpp in "mind_unicode_bridge.cpp" "mind_cxxabi_rtti.cpp"; do
        local src_file="${PORT_DIR}/${port_cpp}"
        local obj_file="${obj_dir}/port_${port_cpp}.o"
        all_objs+=("${obj_file}")
        compile_one "${src_file}" "${obj_file}" &
        pids+=("$!")
    done

    for pid in "${pids[@]}"; do
        wait "${pid}"
    done

    local support_lib="${out_dir}/libladybird_mind_base.a"
    rm -f "${support_lib}"
    "${TOOLCHAIN_DIR}/mind-ar" rcs "${support_lib}" "${all_objs[@]}"

    echo "[ladybird:${arch}] linking js.elf and test262-runner.elf..." >&2
    for tool_pair in "Utilities/js.cpp:js.elf" "Utilities/test262-runner.cpp:test262-runner.elf"; do
        local tool_src="${SRC_ROOT}/${tool_pair%%:*}"
        local tool_bin="${out_dir}/${tool_pair##*:}"
        local tool_obj="${obj_dir}/${tool_pair%%:*}.o"
        mkdir -p "$(dirname "${tool_obj}")"
        "${TOOLCHAIN_DIR}/mind-cxx" "${cxx_flags[@]}" -c "${tool_src}" -o "${tool_obj}"
        "${TOOLCHAIN_DIR}/mind-cxx" \
            --target="${arch}-unknown-mind" \
            -Wl,--allow-multiple-definition \
            "${tool_obj}" \
            "${support_lib}" \
            "${out_dir}/libjs_rust.a" \
            "${out_dir}/libgc_rust.a" \
            -licui18n -licuuc -licudata -lz \
            -o "${tool_bin}"
        python3 -B "${TOOLCHAIN_DIR}/check_elf.py" --arch "${arch}" "${tool_bin}"
    done

    echo "[ladybird:${arch}] OK -> ${out_dir}/js.elf and ${out_dir}/test262-runner.elf" >&2
}

for arch in "${ARCHS[@]}"; do
    build_arch "${arch}"
done
