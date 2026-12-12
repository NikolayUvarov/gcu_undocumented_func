#!/usr/bin/env bash
# Build and stage the MIND Core ports sysroot (`libmind_posix.a`, `libz.a`, headers, and `.pc` metadata)
# into `ports/target/sysroot/<arch>/` for `x86_64-unknown-mind` and/or `aarch64-unknown-mind`
# (650-DEV-0002, 650-DEV-0003, 650-DEV-0007). Kept strictly outside `02_build.sh` per issue 264.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORTS_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
POSIX_DIR="${PORTS_DIR}/posix"
ZLIB_DIR="${PORTS_DIR}/zlib"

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

    sysroot="${MIND_SYSROOT_ROOT:-${PORTS_DIR}/target/sysroot}/${arch}"
    mkdir -p "${sysroot}/include" "${sysroot}/lib/pkgconfig" "${sysroot}/bin"

    posix_target_root="${CARGO_TARGET_DIR:-${POSIX_DIR}/target}"
    cp "${posix_target_root}/${arch}-unknown-mind/release/libmind_posix.a" "${sysroot}/lib/libmind_posix.a"

    # Build first-party safe-Rust `libz.a` (`ports/zlib/`) and weaken duplicate compiler shims.
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${ZLIB_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libz.a"

    cp "${ZLIB_DIR}/include/zconf.h" "${sysroot}/include/zconf.h"
    cp "${ZLIB_DIR}/include/zlib.h" "${sysroot}/include/zlib.h"

    cat > "${sysroot}/lib/pkgconfig/zlib.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
sharedlibdir=\${libdir}
includedir=\${prefix}/include

Name: zlib
Description: MIND Core first-party zlib compression library
Version: 1.3.1

Requires:
Libs: -L\${libdir} -lz
Cflags: -I\${includedir}
EOF

    cat > "${sysroot}/bin/pkg-config" <<EOF
#!/usr/bin/env bash
exec "${SCRIPT_DIR}/mind-pkg-config" --arch "${arch}" "\$@"
EOF
    chmod +x "${sysroot}/bin/pkg-config"
done
