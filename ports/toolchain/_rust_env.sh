#!/usr/bin/env bash
# Resolve and export RUSTUP_TOOLCHAIN from the repository's rust-toolchain.toml whenever the caller runs outside the
# repository working tree (e.g. CMake TryCompile in /tmp) on hosts with no default rustup toolchain configured, and
# expose common/abi.rs's ABI_VERSION so persistent worktrees rebuild libmind_posix.a across ABI bumps.
_MIND_TC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
_MIND_REPO_ROOT="$(cd "${_MIND_TC_DIR}/../.." && pwd)"

if [[ -z "${RUSTUP_TOOLCHAIN:-}" && -f "${_MIND_REPO_ROOT}/rust-toolchain.toml" ]]; then
    _MIND_PINNED_TC="$(awk -F'"' '/^[[:space:]]*channel[[:space:]]*=/ { print $2; exit }' "${_MIND_REPO_ROOT}/rust-toolchain.toml")"
    if [[ -n "${_MIND_PINNED_TC}" ]]; then
        export RUSTUP_TOOLCHAIN="${_MIND_PINNED_TC}"
    fi
fi

MIND_REPO_ABI_VERSION=""
if [[ -f "${_MIND_REPO_ROOT}/common/abi.rs" ]]; then
    MIND_REPO_ABI_VERSION="$(awk '/^[[:space:]]*pub const ABI_VERSION:[[:space:]]*u32[[:space:]]*=/ { gsub(/[^0-9]/, "", $NF); print $NF; exit }' "${_MIND_REPO_ROOT}/common/abi.rs")"
fi

mind_sysroot_needs_rebuild() {
    if [[ "${_MIND_IN_BUILD_SYSROOT:-0}" == "1" ]]; then
        return 1
    fi
    local staticlib="$1"
    local sysroot_dir="$2"
    if [[ ! -f "${staticlib}" || ! -d "${sysroot_dir}/include" || ! -f "${sysroot_dir}/.abi_version" || ! -f "${sysroot_dir}/lib/libskia.a" ]]; then
        return 0
    fi
    if [[ -n "${MIND_REPO_ABI_VERSION}" ]]; then
        local stamped
        stamped="$(tr -d '[:space:]' < "${sysroot_dir}/.abi_version" 2>/dev/null || true)"
        if [[ "${stamped}" != "${MIND_REPO_ABI_VERSION}" ]]; then
            return 0
        fi
    fi
    if [[ -f "${_MIND_REPO_ROOT}/common/abi.rs" && "${_MIND_REPO_ROOT}/common/abi.rs" -nt "${staticlib}" ]]; then
        return 0
    fi
    return 1
}

mind_posix_needs_refresh() {
    if [[ "${_MIND_IN_BUILD_SYSROOT:-0}" == "1" ]]; then
        return 1
    fi
    local staticlib="$1"
    if [[ ! -f "${staticlib}" ]]; then
        return 0
    fi
    local rs
    for rs in "${_MIND_REPO_ROOT}"/ports/posix/src/*.rs \
              "${_MIND_REPO_ROOT}"/ports/toolchain/targets/*-unknown-mind.json \
              "${_MIND_REPO_ROOT}/ports/toolchain/build_sysroot.sh"; do
        if [[ -f "${rs}" && "${rs}" -nt "${staticlib}" ]]; then
            return 0
        fi
    done
    return 1
}

mind_libunwind_needs_refresh() {
    if [[ "${_MIND_IN_BUILD_SYSROOT:-0}" == "1" ]]; then
        return 1
    fi
    local unwind_lib="$1"
    if [[ ! -f "${unwind_lib}" ]]; then
        return 0
    fi
    local src
    for src in "${_MIND_REPO_ROOT}"/ports/libunwind/src/*.rs \
               "${_MIND_REPO_ROOT}"/ports/libunwind/include/*.h; do
        if [[ -f "${src}" && "${src}" -nt "${unwind_lib}" ]]; then
            return 0
        fi
    done
    return 1
}
