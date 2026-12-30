#ifndef _MIND_POSIX_ZMIJ_TO_CHARS_H
#define _MIND_POSIX_ZMIJ_TO_CHARS_H

#include <zmij.h>
#include <system_error>

namespace zmij {

enum class chars_format : uint32_t {
    scientific = 1,
    fixed      = 2,
    hex        = 4,
    general    = 3,
};

struct to_chars_result {
    char *ptr;
    std::errc ec;
};

inline to_chars_result to_chars(
    char *first,
    char *last,
    double value,
    chars_format fmt = chars_format::general,
    int precision = -1
) noexcept {
    if (!first || first >= last) return { first, std::errc::value_too_large };
    size_t cap = static_cast<size_t>(last - first);
    char tmp[1024];
    int n = 0;
    if (fmt == chars_format::fixed) {
        int p = precision >= 0 ? precision : 6;
        n = ::snprintf(tmp, sizeof(tmp), "%.*f", p, value);
    } else if (fmt == chars_format::scientific) {
        int p = precision >= 0 ? precision : 6;
        n = ::snprintf(tmp, sizeof(tmp), "%.*e", p, value);
    } else if (fmt == chars_format::hex) {
        // Strip leading 0x because callers such as AK/Format.cpp prepend "0x".
        char htmp[128];
        int hn = precision >= 0
            ? ::snprintf(htmp, sizeof(htmp), "%.*a", precision, value)
            : ::snprintf(htmp, sizeof(htmp), "%a", value);
        if (hn <= 0) return { first, std::errc::value_too_large };
        const char *hs = htmp;
        if (hs[0] == '-' && hs[1] == '0' && (hs[2] == 'x' || hs[2] == 'X')) {
            tmp[0] = '-';
            ::strcpy(tmp + 1, hs + 3);
            n = hn - 2;
        } else if (hs[0] == '0' && (hs[1] == 'x' || hs[1] == 'X')) {
            ::strcpy(tmp, hs + 2);
            n = hn - 2;
        } else {
            ::strcpy(tmp, hs);
            n = hn;
        }
    } else {
        if (precision < 0) {
            char *end = write(first, cap, value);
            if (end == first) return { first, std::errc::value_too_large };
            return { end, std::errc{} };
        }
        n = ::snprintf(tmp, sizeof(tmp), "%.*g", precision, value);
    }
    if (n <= 0 || static_cast<size_t>(n) > cap || static_cast<size_t>(n) >= sizeof(tmp)) {
        return { first, std::errc::value_too_large };
    }
    ::memcpy(first, tmp, static_cast<size_t>(n));
    return { first + n, std::errc{} };
}

} // namespace zmij

#endif /* _MIND_POSIX_ZMIJ_TO_CHARS_H */
