#!/usr/bin/env bash
# Build `libmind_posix.a` (`ports/posix/`) for `x86_64-unknown-mind` and/or `aarch64-unknown-mind`
# (650-DEV-0002, 650-DEV-0003). Kept strictly outside `02_build.sh` per issue 264.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORTS_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
POSIX_DIR="${PORTS_DIR}/posix"

ARCHS=()
while [[ $# -gt 0 ]]; do
    case "$1" in
        x86_64|aarch64)
            ARCHS+=("$1")
            shift
            ;;
        --all)
            ARCHS=("x86_64" "aarch64")
            shift
            ;;
        *)
            echo "usage: $0 [x86_64|aarch64|--all]" >&2
            exit 2
            ;;
    esac
done

if [[ ${#ARCHS[@]} -eq 0 ]]; then
    ARCHS=("x86_64" "aarch64")
fi

export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-${MIND_BUILD_JOBS:-6}}"

for arch in "${ARCHS[@]}"; do
    spec="${SCRIPT_DIR}/targets/${arch}-unknown-mind.json"
    (
        cd "${POSIX_DIR}"
        RUSTFLAGS="-C relocation-model=pic" \
        cargo build --release --locked \
            -Z build-std=core,alloc,compiler_builtins \
            -Z build-std-features=compiler-builtins-mem \
            -Z json-target-spec \
            --target "${spec}"
    )
done
