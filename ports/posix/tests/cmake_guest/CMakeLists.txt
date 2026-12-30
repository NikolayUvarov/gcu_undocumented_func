cmake_minimum_required(VERSION 3.22)
project(mind_cmake_guest VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
if("cxx_std_23" IN_LIST CMAKE_CXX_COMPILE_FEATURES)
    set(CMAKE_CXX_STANDARD 23)
    set(CMAKE_CXX_STANDARD_REQUIRED ON)
endif()

include(CheckSymbolExists)
include(CheckFunctionExists)

check_symbol_exists(mbrtowc "wchar.h" HAVE_MIND_MBRTOWC)
check_symbol_exists(iswalpha "wctype.h" HAVE_MIND_ISWALPHA)
check_symbol_exists(mbrtoc16 "uchar.h" HAVE_MIND_MBRTOC16)
check_symbol_exists(uname "sys/utsname.h" HAVE_MIND_UNAME)
check_symbol_exists(F_SETLK "fcntl.h" HAVE_MIND_F_SETLK)
check_function_exists(fdatasync HAVE_MIND_FDATASYNC)
check_function_exists(ftruncate HAVE_MIND_FTRUNCATE)
check_function_exists(__mind_absent_symbol_probe_650 HAVE_MIND_ABSENT_PROBE)

foreach(_req IN ITEMS
    HAVE_MIND_MBRTOWC
    HAVE_MIND_ISWALPHA
    HAVE_MIND_MBRTOC16
    HAVE_MIND_UNAME
    HAVE_MIND_F_SETLK
    HAVE_MIND_FDATASYNC
    HAVE_MIND_FTRUNCATE
)
    if(NOT ${_req})
        message(FATAL_ERROR "Expected MIND Core POSIX probe ${_req} to succeed")
    endif()
endforeach()

if(HAVE_MIND_ABSENT_PROBE)
    message(FATAL_ERROR "Negative link probe unexpectedly succeeded — try_compile must link against libmind_posix.a")
endif()

# 650-DEV-0007: Unmodified CMake `find_package(ZLIB REQUIRED)` + `pkg_check_modules(... zlib)` must resolve
# strictly inside `${MIND_SYSROOT_DIR}` and never leak host `/usr/include` or `/usr/lib`.
find_package(ZLIB 1.3 REQUIRED)
set(_mind_zlib_ver "${ZLIB_VERSION}")
if("${_mind_zlib_ver}" STREQUAL "")
    set(_mind_zlib_ver "${ZLIB_VERSION_STRING}")
endif()
if(NOT _mind_zlib_ver STREQUAL "1.3.1")
    message(FATAL_ERROR "Expected sysroot ZLIB version 1.3.1, got '${_mind_zlib_ver}'")
endif()
string(FIND "${ZLIB_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _zlib_inc_pos)
string(FIND "${ZLIB_LIBRARIES}" "${MIND_SYSROOT_DIR}" _zlib_lib_pos)
if(NOT _zlib_inc_pos EQUAL 0 OR NOT _zlib_lib_pos EQUAL 0)
    message(FATAL_ERROR "ZLIB leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${ZLIB_INCLUDE_DIRS}' lib='${ZLIB_LIBRARIES}'")
endif()

find_package(PkgConfig REQUIRED)
pkg_check_modules(PC_ZLIB REQUIRED IMPORTED_TARGET zlib>=1.3)
if(NOT PC_ZLIB_VERSION STREQUAL "1.3.1")
    message(FATAL_ERROR "Expected pkg-config zlib version 1.3.1, got '${PC_ZLIB_VERSION}'")
endif()
string(FIND "${PC_ZLIB_LIBDIR}" "${MIND_SYSROOT_DIR}" _pc_lib_pos)
if(NOT _pc_lib_pos EQUAL 0)
    message(FATAL_ERROR "pkg-config zlib leaked outside MIND sysroot: '${PC_ZLIB_LIBDIR}'")
endif()
pkg_check_modules(PC_HOST_LEAK QUIET glib-2.0)
if(PC_HOST_LEAK_FOUND)
    message(FATAL_ERROR "Host /usr/lib/pkgconfig leaked into MIND cross pkg-config")
endif()

# 650-DEV-0009: Unmodified CMake `find_package(PNG REQUIRED)` (`PNG::PNG`) and `find_package(SQLite3 REQUIRED)`
# (`SQLite::SQLite3`), plus `pkg_check_modules` for `libpng16` and `sqlite3`, strictly inside `${MIND_SYSROOT_DIR}`.
find_package(PNG 1.6 REQUIRED)
if(NOT PNG_VERSION_STRING STREQUAL "1.6.43")
    message(FATAL_ERROR "Expected sysroot PNG_VERSION_STRING 1.6.43, got '${PNG_VERSION_STRING}'")
endif()
string(FIND "${PNG_PNG_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _png_inc_pos)
string(FIND "${PNG_LIBRARY}" "${MIND_SYSROOT_DIR}" _png_lib_pos)
if(NOT _png_inc_pos EQUAL 0 OR NOT _png_lib_pos EQUAL 0)
    message(FATAL_ERROR "PNG leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${PNG_PNG_INCLUDE_DIR}' lib='${PNG_LIBRARY}'")
endif()

find_package(SQLite3 3.46 REQUIRED)
if(NOT SQLite3_VERSION STREQUAL "3.46.1")
    message(FATAL_ERROR "Expected sysroot SQLite3_VERSION 3.46.1, got '${SQLite3_VERSION}'")
endif()
string(FIND "${SQLite3_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _sql_inc_pos)
string(FIND "${SQLite3_LIBRARIES}" "${MIND_SYSROOT_DIR}" _sql_lib_pos)
if(NOT _sql_inc_pos EQUAL 0 OR NOT _sql_lib_pos EQUAL 0)
    message(FATAL_ERROR "SQLite3 leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${SQLite3_INCLUDE_DIRS}' lib='${SQLite3_LIBRARIES}'")
endif()

pkg_check_modules(PC_PNG REQUIRED IMPORTED_TARGET libpng16>=1.6)
pkg_check_modules(PC_SQLITE REQUIRED IMPORTED_TARGET sqlite3>=3.46)
string(FIND "${PC_PNG_LIBDIR}" "${MIND_SYSROOT_DIR}" _pc_png_pos)
string(FIND "${PC_SQLITE_LIBDIR}" "${MIND_SYSROOT_DIR}" _pc_sql_pos)
if(NOT _pc_png_pos EQUAL 0 OR NOT _pc_sql_pos EQUAL 0)
    message(FATAL_ERROR "pkg-config libpng16/sqlite3 leaked outside MIND sysroot")
endif()

# 650-DEV-0010 & 650-DEV-0011: Unmodified CMake `find_package(EXPAT REQUIRED)` (`EXPAT::EXPAT`),
# `find_package(JPEG REQUIRED)` (`JPEG::JPEG`), `find_package(WebP REQUIRED)` (`WebP::webp`), and
# `find_package(Freetype REQUIRED)` (`Freetype::Freetype`), plus `pkg_check_modules`, strictly inside `${MIND_SYSROOT_DIR}`.
find_package(EXPAT 2.6 REQUIRED)
if(NOT EXPAT_VERSION_STRING STREQUAL "2.6.3")
    message(FATAL_ERROR "Expected sysroot EXPAT_VERSION_STRING 2.6.3, got '${EXPAT_VERSION_STRING}'")
endif()
string(FIND "${EXPAT_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _expat_inc_pos)
string(FIND "${EXPAT_LIBRARIES}" "${MIND_SYSROOT_DIR}" _expat_lib_pos)
if(NOT _expat_inc_pos EQUAL 0 OR NOT _expat_lib_pos EQUAL 0)
    message(FATAL_ERROR "EXPAT leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${EXPAT_INCLUDE_DIRS}' lib='${EXPAT_LIBRARIES}'")
endif()

find_package(JPEG 80 REQUIRED)
if(NOT JPEG_VERSION STREQUAL "80")
    message(FATAL_ERROR "Expected sysroot JPEG_VERSION 80, got '${JPEG_VERSION}'")
endif()
string(FIND "${JPEG_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _jpeg_inc_pos)
string(FIND "${JPEG_LIBRARIES}" "${MIND_SYSROOT_DIR}" _jpeg_lib_pos)
if(NOT _jpeg_inc_pos EQUAL 0 OR NOT _jpeg_lib_pos EQUAL 0)
    message(FATAL_ERROR "JPEG leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${JPEG_INCLUDE_DIRS}' lib='${JPEG_LIBRARIES}'")
endif()

find_package(WebP 1.4 REQUIRED)
if(NOT WebP_VERSION STREQUAL "1.4.0")
    message(FATAL_ERROR "Expected sysroot WebP_VERSION 1.4.0, got '${WebP_VERSION}'")
endif()
string(FIND "${WebP_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _webp_inc_pos)
string(FIND "${WebP_LIBRARIES}" "${MIND_SYSROOT_DIR}" _webp_lib_pos)
if(NOT _webp_inc_pos EQUAL 0 OR NOT _webp_lib_pos EQUAL 0)
    message(FATAL_ERROR "WebP leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${WebP_INCLUDE_DIRS}' lib='${WebP_LIBRARIES}'")
endif()

find_package(Freetype 2.13 REQUIRED)
if(NOT FREETYPE_VERSION_STRING STREQUAL "2.13.3")
    message(FATAL_ERROR "Expected sysroot FREETYPE_VERSION_STRING 2.13.3, got '${FREETYPE_VERSION_STRING}'")
endif()
string(FIND "${FREETYPE_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _ft_inc_pos)
string(FIND "${FREETYPE_LIBRARIES}" "${MIND_SYSROOT_DIR}" _ft_lib_pos)
if(NOT _ft_inc_pos EQUAL 0 OR NOT _ft_lib_pos EQUAL 0)
    message(FATAL_ERROR "Freetype leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${FREETYPE_INCLUDE_DIRS}' lib='${FREETYPE_LIBRARIES}'")
endif()

pkg_check_modules(PC_EXPAT_CHECK REQUIRED IMPORTED_TARGET expat>=2.6)
pkg_check_modules(PC_JPEG_CHECK REQUIRED IMPORTED_TARGET libjpeg>=8.0)
pkg_check_modules(PC_WEBP_CHECK REQUIRED IMPORTED_TARGET libwebp>=1.4)
pkg_check_modules(PC_FT_CHECK REQUIRED IMPORTED_TARGET freetype2>=26.0)
foreach(_pc_libdir IN ITEMS "${PC_EXPAT_CHECK_LIBDIR}" "${PC_JPEG_CHECK_LIBDIR}" "${PC_WEBP_CHECK_LIBDIR}" "${PC_FT_CHECK_LIBDIR}")
    string(FIND "${_pc_libdir}" "${MIND_SYSROOT_DIR}" _pc_pos)
    if(NOT _pc_pos EQUAL 0)
        message(FATAL_ERROR "pkg-config library leaked outside MIND sysroot: '${_pc_libdir}'")
    endif()
endforeach()

# 650-DEV-0012: Unmodified CMake `find_package(ICU REQUIRED COMPONENTS uc i18n data)` (`ICU::uc`, `ICU::i18n`,
# `ICU::data`) and `find_package(harfbuzz REQUIRED)` (`harfbuzz::harfbuzz`), plus `pkg_check_modules`,
# strictly inside `${MIND_SYSROOT_DIR}`.
find_package(ICU 75.1 REQUIRED COMPONENTS uc i18n data)
if(NOT ICU_VERSION STREQUAL "75.1")
    message(FATAL_ERROR "Expected sysroot ICU_VERSION 75.1, got '${ICU_VERSION}'")
endif()
string(FIND "${ICU_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _icu_inc_pos)
string(FIND "${ICU_UC_LIBRARIES}" "${MIND_SYSROOT_DIR}" _icu_uc_pos)
string(FIND "${ICU_I18N_LIBRARIES}" "${MIND_SYSROOT_DIR}" _icu_i18n_pos)
string(FIND "${ICU_DATA_LIBRARIES}" "${MIND_SYSROOT_DIR}" _icu_data_pos)
if(NOT _icu_inc_pos EQUAL 0 OR NOT _icu_uc_pos EQUAL 0 OR NOT _icu_i18n_pos EQUAL 0 OR NOT _icu_data_pos EQUAL 0)
    message(FATAL_ERROR "ICU leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${ICU_INCLUDE_DIRS}' libs='${ICU_LIBRARIES}'")
endif()

find_package(harfbuzz 9.0 REQUIRED)
if(NOT harfbuzz_VERSION STREQUAL "9.0.0")
    message(FATAL_ERROR "Expected sysroot harfbuzz_VERSION 9.0.0, got '${harfbuzz_VERSION}'")
endif()
string(FIND "${harfbuzz_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _hb_inc_pos)
string(FIND "${harfbuzz_LIBRARY}" "${MIND_SYSROOT_DIR}" _hb_lib_pos)
if(NOT _hb_inc_pos EQUAL 0 OR NOT _hb_lib_pos EQUAL 0)
    message(FATAL_ERROR "harfbuzz leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${harfbuzz_INCLUDE_DIR}' lib='${harfbuzz_LIBRARY}'")
endif()

pkg_check_modules(PC_ICU_UC_CHECK REQUIRED IMPORTED_TARGET icu-uc>=75.0)
pkg_check_modules(PC_ICU_I18N_CHECK REQUIRED IMPORTED_TARGET icu-i18n>=75.0)
pkg_check_modules(PC_HB_CHECK REQUIRED IMPORTED_TARGET harfbuzz>=9.0)
foreach(_pc_libdir IN ITEMS "${PC_ICU_UC_CHECK_LIBDIR}" "${PC_ICU_I18N_CHECK_LIBDIR}" "${PC_HB_CHECK_LIBDIR}")
    string(FIND "${_pc_libdir}" "${MIND_SYSROOT_DIR}" _pc_pos)
    if(NOT _pc_pos EQUAL 0)
        message(FATAL_ERROR "pkg-config ICU/harfbuzz leaked outside MIND sysroot: '${_pc_libdir}'")
    endif()
endforeach()

# 650-DEV-0013: Unmodified CMake `find_package(Fontconfig REQUIRED)` (`Fontconfig::Fontconfig`),
# `find_package(libunwind REQUIRED)` (`libunwind::unwind`), `find_package(Ogg REQUIRED)` (`Ogg::ogg`),
# and `find_package(Vorbis REQUIRED)` (`Vorbis::vorbis`, `Vorbis::vorbisfile`), plus `pkg_check_modules`,
# strictly inside `${MIND_SYSROOT_DIR}`.
find_package(Fontconfig 2.15 REQUIRED)
if(NOT Fontconfig_VERSION STREQUAL "2.15.0")
    message(FATAL_ERROR "Expected sysroot Fontconfig_VERSION 2.15.0, got '${Fontconfig_VERSION}'")
endif()
string(FIND "${Fontconfig_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _fc_inc_pos)
string(FIND "${Fontconfig_LIBRARIES}" "${MIND_SYSROOT_DIR}" _fc_lib_pos)
if(NOT _fc_inc_pos EQUAL 0 OR NOT _fc_lib_pos EQUAL 0)
    message(FATAL_ERROR "Fontconfig leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${Fontconfig_INCLUDE_DIRS}' lib='${Fontconfig_LIBRARIES}'")
endif()

find_package(libunwind 18.1 REQUIRED)
string(FIND "${libunwind_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _unw_inc_pos)
string(FIND "${libunwind_LIBRARY}" "${MIND_SYSROOT_DIR}" _unw_lib_pos)
if(NOT _unw_inc_pos EQUAL 0 OR NOT _unw_lib_pos EQUAL 0)
    message(FATAL_ERROR "libunwind leaked outside MIND sysroot (${MIND_SYSROOT_DIR})")
endif()

find_package(Ogg 1.3 REQUIRED)
if(NOT Ogg_VERSION STREQUAL "1.3.5")
    message(FATAL_ERROR "Expected sysroot Ogg_VERSION 1.3.5, got '${Ogg_VERSION}'")
endif()
string(FIND "${Ogg_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _ogg_inc_pos)
string(FIND "${Ogg_LIBRARY}" "${MIND_SYSROOT_DIR}" _ogg_lib_pos)
if(NOT _ogg_inc_pos EQUAL 0 OR NOT _ogg_lib_pos EQUAL 0)
    message(FATAL_ERROR "Ogg leaked outside MIND sysroot (${MIND_SYSROOT_DIR})")
endif()

find_package(Vorbis 1.3 REQUIRED)
if(NOT Vorbis_VERSION STREQUAL "1.3.7")
    message(FATAL_ERROR "Expected sysroot Vorbis_VERSION 1.3.7, got '${Vorbis_VERSION}'")
endif()
string(FIND "${Vorbis_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _vorb_inc_pos)
string(FIND "${Vorbis_VORBIS_LIBRARY}" "${MIND_SYSROOT_DIR}" _vorb_lib_pos)
if(NOT _vorb_inc_pos EQUAL 0 OR NOT _vorb_lib_pos EQUAL 0)
    message(FATAL_ERROR "Vorbis leaked outside MIND sysroot (${MIND_SYSROOT_DIR})")
endif()

pkg_check_modules(PC_FC_CHECK REQUIRED IMPORTED_TARGET fontconfig>=2.15)
pkg_check_modules(PC_UNW_CHECK REQUIRED IMPORTED_TARGET libunwind>=18.0)
pkg_check_modules(PC_OGG_CHECK REQUIRED IMPORTED_TARGET ogg>=1.3)
pkg_check_modules(PC_VORBIS_CHECK REQUIRED IMPORTED_TARGET vorbis>=1.3)
pkg_check_modules(PC_VORBISFILE_CHECK REQUIRED IMPORTED_TARGET vorbisfile>=1.3)
foreach(_pc_libdir IN ITEMS "${PC_FC_CHECK_LIBDIR}" "${PC_UNW_CHECK_LIBDIR}" "${PC_OGG_CHECK_LIBDIR}" "${PC_VORBIS_CHECK_LIBDIR}" "${PC_VORBISFILE_CHECK_LIBDIR}")
    string(FIND "${_pc_libdir}" "${MIND_SYSROOT_DIR}" _pc_pos)
    if(NOT _pc_pos EQUAL 0)
        message(FATAL_ERROR "pkg-config Fontconfig/unwind/Ogg/Vorbis leaked outside MIND sysroot: '${_pc_libdir}'")
    endif()
endforeach()

# 650-DEV-0015 & 650-DEV-0016: Unmodified CMake `find_package(OpenSSL REQUIRED)` (`OpenSSL::Crypto`, `OpenSSL::SSL`),
# `find_package(CURL REQUIRED)` (`CURL::libcurl`), `find_package(Brotli REQUIRED)` (`Brotli::brotlidec`, `Brotli::brotlienc`),
# and `find_package(WOFF2 REQUIRED)` (`WOFF2::woff2dec`), plus `pkg_check_modules`, strictly inside `${MIND_SYSROOT_DIR}`.
find_package(OpenSSL 3.3 REQUIRED)
if(NOT OPENSSL_VERSION STREQUAL "3.3.2")
    message(FATAL_ERROR "Expected sysroot OPENSSL_VERSION 3.3.2, got '${OPENSSL_VERSION}'")
endif()
string(FIND "${OPENSSL_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _ossl_inc_pos)
string(FIND "${OPENSSL_CRYPTO_LIBRARY}" "${MIND_SYSROOT_DIR}" _ossl_crypto_pos)
string(FIND "${OPENSSL_SSL_LIBRARY}" "${MIND_SYSROOT_DIR}" _ossl_ssl_pos)
if(NOT _ossl_inc_pos EQUAL 0 OR NOT _ossl_crypto_pos EQUAL 0 OR NOT _ossl_ssl_pos EQUAL 0)
    message(FATAL_ERROR "OpenSSL leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${OPENSSL_INCLUDE_DIR}' libs='${OPENSSL_LIBRARIES}'")
endif()

find_package(CURL 8.10 REQUIRED)
if(NOT CURL_VERSION_STRING STREQUAL "8.10.1")
    message(FATAL_ERROR "Expected sysroot CURL_VERSION_STRING 8.10.1, got '${CURL_VERSION_STRING}'")
endif()
string(FIND "${CURL_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _curl_inc_pos)
if(NOT _curl_inc_pos EQUAL 0)
    message(FATAL_ERROR "CURL leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${CURL_INCLUDE_DIRS}'")
endif()

find_package(Brotli 1.1 REQUIRED)
string(FIND "${BROTLI_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _br_inc_pos)
if(NOT _br_inc_pos EQUAL 0)
    message(FATAL_ERROR "Brotli leaked outside MIND sysroot (${MIND_SYSROOT_DIR})")
endif()

find_package(WOFF2 1.0 REQUIRED)
string(FIND "${WOFF2_INCLUDE_DIR}" "${MIND_SYSROOT_DIR}" _w2_inc_pos)
if(NOT _w2_inc_pos EQUAL 0)
    message(FATAL_ERROR "WOFF2 leaked outside MIND sysroot (${MIND_SYSROOT_DIR})")
endif()

pkg_check_modules(PC_OPENSSL_CHECK REQUIRED IMPORTED_TARGET openssl>=3.3)
pkg_check_modules(PC_LIBSSL_CHECK REQUIRED IMPORTED_TARGET libssl>=3.3)
pkg_check_modules(PC_LIBCRYPTO_CHECK REQUIRED IMPORTED_TARGET libcrypto>=3.3)
pkg_check_modules(PC_CURL_CHECK REQUIRED IMPORTED_TARGET libcurl>=8.10)
pkg_check_modules(PC_BROTLIDEC_CHECK REQUIRED IMPORTED_TARGET libbrotlidec>=1.1)
pkg_check_modules(PC_BROTLIENC_CHECK REQUIRED IMPORTED_TARGET libbrotlienc>=1.1)
pkg_check_modules(PC_WOFF2DEC_CHECK REQUIRED IMPORTED_TARGET libwoff2dec>=1.0)
foreach(_pc_libdir IN ITEMS
    "${PC_OPENSSL_CHECK_LIBDIR}"
    "${PC_LIBSSL_CHECK_LIBDIR}"
    "${PC_LIBCRYPTO_CHECK_LIBDIR}"
    "${PC_CURL_CHECK_LIBDIR}"
    "${PC_BROTLIDEC_CHECK_LIBDIR}"
    "${PC_BROTLIENC_CHECK_LIBDIR}"
    "${PC_WOFF2DEC_CHECK_LIBDIR}"
)
    string(FIND "${_pc_libdir}" "${MIND_SYSROOT_DIR}" _pc_pos)
    if(NOT _pc_pos EQUAL 0)
        message(FATAL_ERROR "pkg-config OpenSSL/CURL/Brotli/WOFF2 leaked outside MIND sysroot: '${_pc_libdir}'")
    endif()
endforeach()

# 650-DEV-0017: Unmodified CMake `find_package(unofficial-skia CONFIG REQUIRED)` (`unofficial::skia::skia`)
# and `pkg_check_modules(PC_SKIA_CHECK REQUIRED IMPORTED_TARGET skia=148)`, strictly inside `${MIND_SYSROOT_DIR}`.
find_package(unofficial-skia CONFIG REQUIRED)
string(FIND "${SKIA_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _skia_inc_pos)
string(FIND "${SKIA_LIBRARIES}" "${MIND_SYSROOT_DIR}" _skia_lib_pos)
if(NOT _skia_inc_pos EQUAL 0 OR NOT _skia_lib_pos EQUAL 0)
    message(FATAL_ERROR "Skia leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${SKIA_INCLUDE_DIRS}' lib='${SKIA_LIBRARIES}'")
endif()
pkg_check_modules(PC_SKIA_CHECK REQUIRED IMPORTED_TARGET skia=148)
string(FIND "${PC_SKIA_CHECK_LIBDIR}" "${MIND_SYSROOT_DIR}" _pc_skia_pos)
if(NOT _pc_skia_pos EQUAL 0)
    message(FATAL_ERROR "pkg-config skia leaked outside MIND sysroot: '${PC_SKIA_CHECK_LIBDIR}'")
endif()

add_library(guest_c11_wide STATIC c11_wide_posix.c)
target_compile_options(guest_c11_wide PRIVATE -O2 -Wall -Wextra)

add_library(guest_zlib_check STATIC zlib_check.c)
target_compile_options(guest_zlib_check PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_zlib_check PUBLIC ZLIB::ZLIB)

add_library(guest_png_sqlite STATIC png_sqlite_check.cpp)
target_compile_options(guest_png_sqlite PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_png_sqlite PUBLIC PNG::PNG SQLite::SQLite3)

add_library(guest_codecs_font STATIC codecs_font_check.cpp)
target_compile_options(guest_codecs_font PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_codecs_font PUBLIC EXPAT::EXPAT JPEG::JPEG WebP::webp Freetype::Freetype PNG::PNG ZLIB::ZLIB)

add_library(guest_icu_hb STATIC icu_hb_check.cpp)
target_compile_options(guest_icu_hb PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_icu_hb PUBLIC ICU::i18n ICU::uc ICU::data harfbuzz::harfbuzz Freetype::Freetype ZLIB::ZLIB)

add_library(guest_fc_unwind_audio STATIC fc_unwind_audio_check.cpp)
target_compile_options(guest_fc_unwind_audio PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_fc_unwind_audio PUBLIC Fontconfig::Fontconfig harfbuzz::harfbuzz Freetype::Freetype EXPAT::EXPAT ZLIB::ZLIB libunwind::unwind Vorbis::vorbisfile Vorbis::vorbis Ogg::ogg)

add_library(guest_openssl_curl_woff2 STATIC openssl_curl_woff2_check.cpp)
target_compile_options(guest_openssl_curl_woff2 PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_openssl_curl_woff2 PUBLIC CURL::libcurl OpenSSL::SSL OpenSSL::Crypto WOFF2::woff2dec Brotli::brotlidec Brotli::brotlienc harfbuzz::harfbuzz Freetype::Freetype ZLIB::ZLIB)

add_library(guest_cxx23_fs STATIC cxx23_streams_fs.cpp)
target_compile_options(guest_cxx23_fs PRIVATE -O2 -Wall -Wextra)

add_library(guest_skia_check STATIC skia_check.cpp)
target_compile_options(guest_skia_check PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_skia_check PUBLIC unofficial::skia::skia)

add_library(guest_eh_rtti STATIC eh_rtti_check.cpp)
target_compile_options(guest_eh_rtti PRIVATE -O2 -Wall -Wextra -fexceptions -frtti)

mind_add_executable(cmkguest main.cpp)
target_compile_options(cmkguest PRIVATE -O2 -Wall -Wextra)
target_link_libraries(cmkguest PRIVATE guest_cxx23_fs guest_c11_wide guest_zlib_check guest_png_sqlite guest_codecs_font guest_icu_hb guest_fc_unwind_audio guest_openssl_curl_woff2 guest_skia_check guest_eh_rtti)
