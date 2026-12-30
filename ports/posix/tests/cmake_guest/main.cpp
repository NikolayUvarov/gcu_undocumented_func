// Executable entry target built by CMake + Ninja (`cmkguest.elf`, 650-DEV-0006..0016).
#include "guest_api.h"

#include <cstdlib>
#include <cstring>
#include <iostream>
#include <mind/request.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES | MIND_REQUEST_NETWORK | MIND_REQUEST_TLS, 64);
MIND_ABOUT("cmkguest — CMake+Ninja C11 + ZLIB/PNG/SQLite3 + C++23 chrono/streams/filesystem check (650-DEV-0015)");

int main(int argc, char** argv) {
    int valid_https_port = 0;
    int rogue_https_port = 0;
    const char* ca_pem_path = "";
    for (int i = 1; i < argc; ++i) {
        if (std::strcmp(argv[i], "--https") == 0 && i + 2 < argc) {
            valid_https_port = std::atoi(argv[i + 1]);
            rogue_https_port = std::atoi(argv[i + 2]);
            i += 2;
            if (i + 1 < argc && argv[i + 1][0] != '-') {
                ca_pem_path = argv[i + 1];
                ++i;
            }
        }
    }

    if (run_c11_wide_and_posix_probes() != 0) {
        return 1;
    }
    if (run_zlib_sysroot_checks() != 0) {
        return 1;
    }
    if (run_png_and_sqlite_sysroot_checks() != 0) {
        return 1;
    }
    if (run_codecs_and_freetype_sysroot_checks() != 0) {
        return 1;
    }
    if (run_icu_and_harfbuzz_sysroot_checks() != 0) {
        return 1;
    }
    if (run_fontconfig_unwind_and_audio_sysroot_checks() != 0) {
        return 1;
    }
    if (run_openssl_curl_brotli_and_woff2_sysroot_checks(
            valid_https_port, rogue_https_port, ca_pem_path) != 0) {
        return 1;
    }
    if (run_cxx23_chrono_streams_filesystem() != 0) {
        return 1;
    }
    if (run_skia_and_posix_ext_checks() != 0) {
        return 1;
    }
    if (run_eh_rtti_cmake_checks() != 0) {
        return 1;
    }
    std::cout << "CMAKE_GUEST_SMOKE PASS" << std::endl;
    return 0;
}
