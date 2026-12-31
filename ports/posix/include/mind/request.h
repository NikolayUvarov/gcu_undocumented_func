#ifndef _MIND_POSIX_MIND_REQUEST_H
#define _MIND_POSIX_MIND_REQUEST_H

/*
 * Explicit capability request note (`.note.mind.request` ELF64 `PT_NOTE`) for ported C/C++ binaries on MIND Core
 * (MC-3.11, 262-KRN-0356, 100005-KRN-0416, 650-DEV-0018, ABI 53+).
 * Matches `libmind::process::elf_request_note`: 12-byte `Elf64_Nhdr` (namesz=5, descsz=20, type=1) + 8-byte padded
 * `"MIND\0"` owner + 8-byte `"MINDREQ2"` magic + little-endian u32 flags + u32 memory_mib + u32 more (40 bytes total).
 * As with native Rust programs, `.note.mind.request` asks the launcher; it never grants ambient authority.
 */

#include <stdint.h>

#define MIND_REQUEST_CONSOLE   (1U << 0)
#define MIND_REQUEST_SYSINFO   (1U << 1)
#define MIND_REQUEST_FILE      (1U << 2)
#define MIND_REQUEST_LIFECYCLE (1U << 3)
#define MIND_REQUEST_LOG       (1U << 4)
#define MIND_REQUEST_FILES     (1U << 5)
#define MIND_REQUEST_NETWORK   (1U << 6)
#define MIND_REQUEST_WINDOW    (1U << 8)
#define MIND_REQUEST_TLS       (1U << 17)
#define MIND_REQUEST_PARSE     (1U << 18)
#define MIND_REQUEST_CLIPBOARD (1U << 19)
#define MIND_REQUEST_OWN       (1U << 25)
#define MIND_REQUEST_SECRETS   (1U << 26)

#define MIND_REQUEST_MORE_NONE  0U
#define MIND_REQUEST_MORE_BENCH (1U << 0)

struct __mind_request_note {
    uint32_t namesz;
    uint32_t descsz;
    uint32_t type;
    uint8_t owner[8];
    uint8_t magic[8];
    uint32_t flags;
    uint32_t memory_mib;
    uint32_t more;
};

#define MIND_REQUEST_NOTE_INIT_MORE(req_flags, req_memory_mib, req_more) \
    { \
        5U, \
        20U, \
        1U, \
        { 'M', 'I', 'N', 'D', 0, 0, 0, 0 }, \
        { 'M', 'I', 'N', 'D', 'R', 'E', 'Q', '2' }, \
        (uint32_t)(req_flags), \
        (uint32_t)(req_memory_mib), \
        (uint32_t)(req_more) \
    }

#define MIND_REQUEST_NOTE_INIT(req_flags, req_memory_mib) \
    MIND_REQUEST_NOTE_INIT_MORE((req_flags), (req_memory_mib), MIND_REQUEST_MORE_NONE)

#define MIND_REQUEST_MORE(req_flags, req_memory_mib, req_more) \
    __attribute__((used, section(".note.mind.request"), aligned(4))) \
    static const struct __mind_request_note __mind_req_note = \
        MIND_REQUEST_NOTE_INIT_MORE((req_flags), (req_memory_mib), (req_more))

#define MIND_REQUEST(req_flags, req_memory_mib) \
    MIND_REQUEST_MORE((req_flags), (req_memory_mib), MIND_REQUEST_MORE_NONE)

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
