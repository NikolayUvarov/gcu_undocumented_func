#!/usr/bin/env bash
# Build and stage the MIND Core ports sysroot (`libmind_posix.a`, `libz.a`, `libpng16.a`/`libpng.a`, `libsqlite3.a`,
# `libexpat.a`, `libjpeg.a`, `libwebp.a`, `libfreetype.a`, headers, `.pc` metadata, and CMake package configs)
# into `ports/target/sysroot/<arch>/` for `x86_64-unknown-mind` and/or `aarch64-unknown-mind`
# (650-DEV-0002, 650-DEV-0003, 650-DEV-0007, 650-DEV-0009, 650-DEV-0010, 650-DEV-0011).
# Kept strictly outside `02_build.sh` per issue 264.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORTS_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
POSIX_DIR="${PORTS_DIR}/posix"
ZLIB_DIR="${PORTS_DIR}/zlib"
LIBPNG_DIR="${PORTS_DIR}/libpng"
SQLITE_DIR="${PORTS_DIR}/sqlite"
EXPAT_DIR="${PORTS_DIR}/expat"
LIBJPEG_DIR="${PORTS_DIR}/libjpeg"
LIBWEBP_DIR="${PORTS_DIR}/libwebp"
FREETYPE_DIR="${PORTS_DIR}/freetype"
ICU_DIR="${PORTS_DIR}/icu"
HARFBUZZ_DIR="${PORTS_DIR}/harfbuzz"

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

    # Build first-party safe-Rust `libpng16.a` (`ports/libpng/`, 650-DEV-0009).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${LIBPNG_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libpng16.a"
    cp "${sysroot}/lib/libpng16.a" "${sysroot}/lib/libpng.a"

    mkdir -p "${sysroot}/include/libpng16"
    cp "${LIBPNG_DIR}/include/pngconf.h" "${sysroot}/include/pngconf.h"
    cp "${LIBPNG_DIR}/include/png.h" "${sysroot}/include/png.h"
    cp "${LIBPNG_DIR}/include/pngconf.h" "${sysroot}/include/libpng16/pngconf.h"
    cp "${LIBPNG_DIR}/include/png.h" "${sysroot}/include/libpng16/png.h"

    cat > "${sysroot}/lib/pkgconfig/libpng16.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include/libpng16

Name: libpng
Description: MIND Core first-party PNG codec (libpng 1.6 ABI)
Version: 1.6.43
Requires.private: zlib
Libs: -L\${libdir} -lpng16 -lz
Cflags: -I\${includedir}
EOF
    cp "${sysroot}/lib/pkgconfig/libpng16.pc" "${sysroot}/lib/pkgconfig/libpng.pc"

    # Build first-party safe-Rust `libsqlite3.a` (`ports/sqlite/`, 650-DEV-0009).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${SQLITE_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libsqlite3.a"

    cp "${SQLITE_DIR}/include/sqlite3.h" "${sysroot}/include/sqlite3.h"

    cat > "${sysroot}/lib/pkgconfig/sqlite3.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: SQLite
Description: MIND Core first-party embedded SQL database engine (SQLite 3 ABI)
Version: 3.46.1
Libs: -L\${libdir} -lsqlite3
Cflags: -I\${includedir}
EOF

    # Build first-party safe-Rust `libexpat.a` (`ports/expat/`, 650-DEV-0010).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${EXPAT_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libexpat.a"

    cp "${EXPAT_DIR}/include/expat_external.h" "${sysroot}/include/expat_external.h"
    cp "${EXPAT_DIR}/include/expat.h" "${sysroot}/include/expat.h"

    cat > "${sysroot}/lib/pkgconfig/expat.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: expat
Description: MIND Core first-party streaming XML 1.0 + Namespaces SAX parser (Expat 2.6 ABI)
Version: 2.6.3
Libs: -L\${libdir} -lexpat
Cflags: -I\${includedir}
EOF

    # Build first-party safe-Rust `libjpeg.a` (`ports/libjpeg/`, 650-DEV-0010).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${LIBJPEG_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libjpeg.a"

    cp "${LIBJPEG_DIR}/include/jconfig.h" "${sysroot}/include/jconfig.h"
    cp "${LIBJPEG_DIR}/include/jmorecfg.h" "${sysroot}/include/jmorecfg.h"
    cp "${LIBJPEG_DIR}/include/jerror.h" "${sysroot}/include/jerror.h"
    cp "${LIBJPEG_DIR}/include/jpeglib.h" "${sysroot}/include/jpeglib.h"

    cat > "${sysroot}/lib/pkgconfig/libjpeg.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: libjpeg
Description: MIND Core first-party baseline & progressive DCT JPEG codec (IJG libjpeg 8.0 ABI)
Version: 8.0.0
Libs: -L\${libdir} -ljpeg
Cflags: -I\${includedir}
EOF

    # Build first-party safe-Rust `libwebp.a` (`ports/libwebp/`, 650-DEV-0010).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${LIBWEBP_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libwebp.a"

    mkdir -p "${sysroot}/include/webp" "${sysroot}/lib/cmake/WebP"
    cp "${LIBWEBP_DIR}/include/webp/types.h" "${sysroot}/include/webp/types.h"
    cp "${LIBWEBP_DIR}/include/webp/decode.h" "${sysroot}/include/webp/decode.h"
    cp "${LIBWEBP_DIR}/include/webp/encode.h" "${sysroot}/include/webp/encode.h"

    cat > "${sysroot}/lib/pkgconfig/libwebp.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: libwebp
Description: MIND Core first-party lossless VP8L & intra VP8 WebP codec (libwebp 1.4 ABI)
Version: 1.4.0
Libs: -L\${libdir} -lwebp
Cflags: -I\${includedir}
EOF

    cat > "${sysroot}/lib/cmake/WebP/WebPConfig.cmake" <<'EOF'
get_filename_component(_WEBP_CMAKE_DIR "${CMAKE_CURRENT_LIST_DIR}" REALPATH)
get_filename_component(_WEBP_PREFIX "${_WEBP_CMAKE_DIR}/../../.." REALPATH)

set(WebP_FOUND TRUE)
set(WEBP_FOUND TRUE)
set(WebP_VERSION "1.4.0")
set(WebP_INCLUDE_DIR "${_WEBP_PREFIX}/include")
set(WebP_INCLUDE_DIRS "${_WEBP_PREFIX}/include")
set(WebP_LIBRARY "${_WEBP_PREFIX}/lib/libwebp.a")
set(WebP_LIBRARIES "${_WEBP_PREFIX}/lib/libwebp.a")

if(NOT TARGET WebP::webp)
    add_library(WebP::webp STATIC IMPORTED)
    set_target_properties(WebP::webp PROPERTIES
        IMPORTED_LOCATION "${WebP_LIBRARY}"
        INTERFACE_INCLUDE_DIRECTORIES "${WebP_INCLUDE_DIR}"
    )
endif()

if(NOT TARGET WebP::webpdecoder)
    add_library(WebP::webpdecoder INTERFACE IMPORTED)
    set_target_properties(WebP::webpdecoder PROPERTIES
        INTERFACE_LINK_LIBRARIES WebP::webp
    )
endif()
EOF

    cat > "${sysroot}/lib/cmake/WebP/WebPConfigVersion.cmake" <<'EOF'
set(PACKAGE_VERSION "1.4.0")
if(PACKAGE_VERSION VERSION_LESS PACKAGE_FIND_VERSION)
    set(PACKAGE_VERSION_COMPATIBLE FALSE)
else()
    if("${PACKAGE_FIND_VERSION_MAJOR}" STREQUAL "" OR "1" STREQUAL "${PACKAGE_FIND_VERSION_MAJOR}")
        set(PACKAGE_VERSION_COMPATIBLE TRUE)
    else()
        set(PACKAGE_VERSION_COMPATIBLE FALSE)
    endif()
    if(PACKAGE_FIND_VERSION STREQUAL PACKAGE_VERSION)
        set(PACKAGE_VERSION_EXACT TRUE)
    endif()
endif()
EOF

    # Build first-party safe-Rust `libfreetype.a` (`ports/freetype/`, 650-DEV-0011).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${FREETYPE_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libfreetype.a"

    mkdir -p "${sysroot}/include/freetype2/freetype/config" "${sysroot}/include/freetype/config"
    cp "${FREETYPE_DIR}/include/ft2build.h" "${sysroot}/include/freetype2/ft2build.h"
    cp "${FREETYPE_DIR}/include/freetype/config/ftheader.h" "${sysroot}/include/freetype2/freetype/config/ftheader.h"
    for fth in fttypes.h ftimage.h fterrors.h freetype.h ftoutln.h ftglyph.h; do
        cp "${FREETYPE_DIR}/include/freetype/${fth}" "${sysroot}/include/freetype2/freetype/${fth}"
    done
    cp "${FREETYPE_DIR}/include/ft2build.h" "${sysroot}/include/ft2build.h"
    cp "${FREETYPE_DIR}/include/freetype/config/ftheader.h" "${sysroot}/include/freetype/config/ftheader.h"
    for fth in fttypes.h ftimage.h fterrors.h freetype.h ftoutln.h ftglyph.h; do
        cp "${FREETYPE_DIR}/include/freetype/${fth}" "${sysroot}/include/freetype/${fth}"
    done

    cat > "${sysroot}/lib/pkgconfig/freetype2.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include/freetype2

Name: FreeType 2
Description: MIND Core first-party TrueType/OpenType/WOFF1 font engine (FreeType 2.13 ABI)
Version: 26.2.20
Requires.private: zlib
Libs: -L\${libdir} -lfreetype
Cflags: -I\${includedir}
EOF

    # Build first-party safe-Rust `libicuuc.a` + companion `libicui18n.a` / `libicudata.a` (`ports/icu/`, 650-DEV-0012).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${ICU_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libicuuc.a"

    icu_obj_dir="${TMPDIR:-/tmp}/mind-icu-stubs-${arch}-$$"
    mkdir -p "${icu_obj_dir}"
    "${SCRIPT_DIR}/mind-cc" --target="${arch}-unknown-mind" -fPIE -fno-plt \
        -c "${ICU_DIR}/stubs/icui18n_stub.c" -o "${icu_obj_dir}/icui18n_stub.o"
    "${SCRIPT_DIR}/mind-cc" --target="${arch}-unknown-mind" -fPIE -fno-plt \
        -c "${ICU_DIR}/stubs/icudata_stub.c" -o "${icu_obj_dir}/icudata_stub.o"
    rm -f "${sysroot}/lib/libicui18n.a" "${sysroot}/lib/libicudata.a"
    "${SCRIPT_DIR}/mind-ar" rcs "${sysroot}/lib/libicui18n.a" "${icu_obj_dir}/icui18n_stub.o"
    "${SCRIPT_DIR}/mind-ranlib" "${sysroot}/lib/libicui18n.a"
    "${SCRIPT_DIR}/mind-ar" rcs "${sysroot}/lib/libicudata.a" "${icu_obj_dir}/icudata_stub.o"
    "${SCRIPT_DIR}/mind-ranlib" "${sysroot}/lib/libicudata.a"
    rm -rf "${icu_obj_dir}"

    mkdir -p "${sysroot}/include/unicode"
    for icuh in uvernum.h utypes.h uchar.h utf8.h utf16.h ustring.h unorm2.h ubidi.h ubrk.h ucnv.h uloc.h; do
        cp "${ICU_DIR}/include/unicode/${icuh}" "${sysroot}/include/unicode/${icuh}"
    done

    cat > "${sysroot}/lib/pkgconfig/icu-uc.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: icu-uc
Description: MIND Core first-party International Components for Unicode (Common & Data, ICU 75.1 ABI)
Version: 75.1
Libs: -L\${libdir} -licuuc -licudata
Cflags: -I\${includedir}
EOF

    cat > "${sysroot}/lib/pkgconfig/icu-i18n.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: icu-i18n
Description: MIND Core first-party International Components for Unicode (Internationalization, ICU 75.1 ABI)
Version: 75.1
Requires: icu-uc
Libs: -L\${libdir} -licui18n -licuuc -licudata
Cflags: -I\${includedir}
EOF

    # Build first-party safe-Rust `libharfbuzz.a` (`ports/harfbuzz/`, 650-DEV-0012).
    "${SCRIPT_DIR}/mind-cargo" staticlib \
        --arch "${arch}" \
        --manifest-path "${HARFBUZZ_DIR}/Cargo.toml" \
        -o "${sysroot}/lib/libharfbuzz.a"

    mkdir -p "${sysroot}/include/harfbuzz" "${sysroot}/lib/cmake/harfbuzz"
    for hbh in hb-version.h hb.h hb-ft.h hb-ot.h; do
        cp "${HARFBUZZ_DIR}/include/harfbuzz/${hbh}" "${sysroot}/include/harfbuzz/${hbh}"
    done

    cat > "${sysroot}/lib/pkgconfig/harfbuzz.pc" <<EOF
prefix=${sysroot}
exec_prefix=\${prefix}
libdir=\${exec_prefix}/lib
includedir=\${prefix}/include

Name: harfbuzz
Description: MIND Core first-party HarfBuzz OpenType text shaping engine (HarfBuzz 9.0 ABI)
Version: 9.0.0
Requires.private: freetype2
Libs: -L\${libdir} -lharfbuzz -lfreetype
Cflags: -I\${includedir}/harfbuzz -I\${includedir}
EOF

    cat > "${sysroot}/lib/cmake/harfbuzz/harfbuzzConfig.cmake" <<'EOF'
get_filename_component(_HB_CMAKE_DIR "${CMAKE_CURRENT_LIST_DIR}" REALPATH)
get_filename_component(_HB_PREFIX "${_HB_CMAKE_DIR}/../../.." REALPATH)

set(harfbuzz_FOUND TRUE)
set(HARFBUZZ_FOUND TRUE)
set(harfbuzz_VERSION "9.0.0")
set(harfbuzz_INCLUDE_DIR "${_HB_PREFIX}/include/harfbuzz")
set(harfbuzz_INCLUDE_DIRS "${_HB_PREFIX}/include/harfbuzz;${_HB_PREFIX}/include")
set(harfbuzz_LIBRARY "${_HB_PREFIX}/lib/libharfbuzz.a")
set(harfbuzz_LIBRARIES "${_HB_PREFIX}/lib/libharfbuzz.a;${_HB_PREFIX}/lib/libfreetype.a")

if(NOT TARGET harfbuzz::harfbuzz)
    add_library(harfbuzz::harfbuzz STATIC IMPORTED)
    set_target_properties(harfbuzz::harfbuzz PROPERTIES
        IMPORTED_LOCATION "${harfbuzz_LIBRARY}"
        INTERFACE_INCLUDE_DIRECTORIES "${harfbuzz_INCLUDE_DIRS}"
        INTERFACE_LINK_LIBRARIES "${_HB_PREFIX}/lib/libfreetype.a"
    )
endif()
EOF

    cat > "${sysroot}/lib/cmake/harfbuzz/harfbuzzConfigVersion.cmake" <<'EOF'
set(PACKAGE_VERSION "9.0.0")
if(PACKAGE_VERSION VERSION_LESS PACKAGE_FIND_VERSION)
    set(PACKAGE_VERSION_COMPATIBLE FALSE)
else()
    if("${PACKAGE_FIND_VERSION_MAJOR}" STREQUAL "" OR "9" STREQUAL "${PACKAGE_FIND_VERSION_MAJOR}")
        set(PACKAGE_VERSION_COMPATIBLE TRUE)
    else()
        set(PACKAGE_VERSION_COMPATIBLE FALSE)
    endif()
    if(PACKAGE_FIND_VERSION STREQUAL PACKAGE_VERSION)
        set(PACKAGE_VERSION_EXACT TRUE)
    endif()
endif()
EOF

    cat > "${sysroot}/bin/pkg-config" <<EOF
#!/usr/bin/env bash
exec "${SCRIPT_DIR}/mind-pkg-config" --arch "${arch}" "\$@"
EOF
    chmod +x "${sysroot}/bin/pkg-config"
done
