#ifndef MIND_CMAKE_GUEST_API_H
#define MIND_CMAKE_GUEST_API_H

#ifdef __cplusplus
extern "C" {
#endif

int run_c11_wide_and_posix_probes(void);
int run_cxx23_chrono_streams_filesystem(void);
int run_zlib_sysroot_checks(void);
int run_png_and_sqlite_sysroot_checks(void);
int run_codecs_and_freetype_sysroot_checks(void);
int run_icu_and_harfbuzz_sysroot_checks(void);
int run_fontconfig_unwind_and_audio_sysroot_checks(void);
int run_openssl_curl_brotli_and_woff2_sysroot_checks(
    int valid_https_port,
    int rogue_https_port,
    const char* ca_pem_path);
int run_skia_and_posix_ext_checks(void);
int run_eh_rtti_cmake_checks(void);

#ifdef __cplusplus
}
#endif

#endif /* MIND_CMAKE_GUEST_API_H */
