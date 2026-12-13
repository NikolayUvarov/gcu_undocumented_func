// Executable entry target built by CMake + Ninja (`cmkguest.elf`, 650-DEV-0006 & 650-DEV-0007).
#include "guest_api.h"

#include <iostream>
#include <mind/request.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 64);
MIND_ABOUT("cmkguest — CMake+Ninja C11 + ZLIB/PNG/SQLite3 + C++23 chrono/streams/filesystem check (650-DEV-0009)");

int main() {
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
    if (run_cxx23_chrono_streams_filesystem() != 0) {
        return 1;
    }
    std::cout << "CMAKE_GUEST_SMOKE PASS" << std::endl;
    return 0;
}
