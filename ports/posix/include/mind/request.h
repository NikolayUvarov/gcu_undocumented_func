#ifndef _MIND_POSIX_MIND_REQUEST_H
#define _MIND_POSIX_MIND_REQUEST_H

/*
 * Explicit capability request note (`.mind_request`) for ported C/C++ binaries on MIND Core (MC-3.11, 650-DEV-0002).
 * Matches `libmind::process::request_note`: 8-byte `"MINDREQ1"` magic + little-endian u32 flags + u32 memory_mib.
 * As with native Rust programs, `.mind_request` asks the launcher; it never grants ambient authority.
 */

#include <stdint.h>

#define MIND_REQUEST_CONSOLE  (1U << 0)
#define MIND_REQUEST_SYSINFO  (1U << 1)
#define MIND_REQUEST_FILE     (1U << 2)
#define MIND_REQUEST_LOG      (1U << 4)
#define MIND_REQUEST_FILES    (1U << 5)
#define MIND_REQUEST_NETWORK  (1U << 6)
#define MIND_REQUEST_WINDOW   (1U << 8)
#define MIND_REQUEST_TLS      (1U << 17)
#define MIND_REQUEST_PARSE    (1U << 18)
#define MIND_REQUEST_OWN      (1U << 25)

struct __mind_request_note {
    uint8_t magic[8];
    uint32_t flags;
    uint32_t memory_mib;
};

#define MIND_REQUEST(req_flags, req_memory_mib) \
    __attribute__((used, section(".mind_request"), aligned(4))) \
    static const struct __mind_request_note __mind_req_note = { \
        { 'M', 'I', 'N', 'D', 'R', 'E', 'Q', '1' }, \
        (uint32_t)(req_flags), \
        (uint32_t)(req_memory_mib) \
    }

#ifndef __cplusplus
#define MIND_ABOUT(about_literal) \
    __attribute__((used, section(".mind_about"), aligned(1))) \
    static const char __mind_about_note[sizeof(about_literal) - 1] = about_literal
#else
template <unsigned long N>
struct __mind_about_blob {
    char bytes[N];
    constexpr __mind_about_blob(const char (&lit)[N + 1]) : bytes{} {
        for (unsigned long i = 0; i < N; ++i) {
            bytes[i] = lit[i];
        }
    }
};
#define MIND_ABOUT(about_literal) \
    __attribute__((used, section(".mind_about"), aligned(1))) \
    static constexpr __mind_about_blob<sizeof(about_literal) - 1> __mind_about_note(about_literal)
#endif

#endif /* _MIND_POSIX_MIND_REQUEST_H */
