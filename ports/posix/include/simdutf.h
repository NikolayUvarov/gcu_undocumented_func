#ifndef _MIND_POSIX_SIMDUTF_H
#define _MIND_POSIX_SIMDUTF_H

#include <cstddef>
#include <cstdint>

namespace simdutf {

enum error_code {
    SUCCESS = 0,
    HEADER_BITS,
    TOO_SHORT,
    TOO_LONG,
    OVERLONG,
    TOO_LARGE,
    SURROGATE,
    INVALID_BASE64_CHARACTER,
    BASE64_INPUT_REMAINDER,
    BASE64_EXTRA_BITS,
    OUTPUT_BUFFER_TOO_SMALL,
    OTHER
};

struct result {
    error_code error{SUCCESS};
    size_t count{0};
    constexpr result() noexcept = default;
    constexpr result(error_code e, size_t c) noexcept : error(e), count(c) {}
};

struct full_result {
    error_code error{SUCCESS};
    size_t input_count{0};
    size_t output_count{0};
    constexpr full_result() noexcept = default;
    constexpr full_result(error_code e, size_t in_c, size_t out_c) noexcept
        : error(e), input_count(in_c), output_count(out_c) {}
};

enum base64_options : uint64_t {
    base64_default              = 0,
    base64_url                  = 1,
    base64_reverse_padding      = 2,
    base64_default_no_padding   = base64_default | base64_reverse_padding,
    base64_url_with_padding     = base64_url | base64_reverse_padding,
};

enum last_chunk_handling_options : uint64_t {
    loose               = 0,
    strict              = 1,
    stop_before_partial = 2,
};

constexpr bool validate_ascii(const char *buf, size_t len) noexcept {
    for (size_t i = 0; i < len; ++i) {
        if (static_cast<unsigned char>(buf[i]) >= 0x80u) return false;
    }
    return true;
}

constexpr bool validate_utf16_as_ascii(const char16_t *buf, size_t len) noexcept {
    for (size_t i = 0; i < len; ++i) {
        if (static_cast<uint16_t>(buf[i]) >= 0x80u) return false;
    }
    return true;
}

constexpr result validate_utf8_with_errors(const char *buf, size_t len) noexcept {
    size_t i = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) {
            ++i;
        } else if ((b0 & 0xE0u) == 0xC0u) {
            if (b0 < 0xC2u) return { OVERLONG, i };
            if (i + 1 >= len) return { TOO_SHORT, i };
            if ((static_cast<uint8_t>(buf[i + 1]) & 0xC0u) != 0x80u) return { TOO_LONG, i };
            i += 2;
        } else if ((b0 & 0xF0u) == 0xE0u) {
            if (i + 2 >= len) return { TOO_SHORT, i };
            uint8_t b1 = static_cast<uint8_t>(buf[i + 1]);
            uint8_t b2 = static_cast<uint8_t>(buf[i + 2]);
            if ((b1 & 0xC0u) != 0x80u || (b2 & 0xC0u) != 0x80u) return { TOO_LONG, i };
            if (b0 == 0xE0u && b1 < 0xA0u) return { OVERLONG, i };
            if (b0 == 0xEDu && b1 >= 0xA0u) return { SURROGATE, i };
            i += 3;
        } else if ((b0 & 0xF8u) == 0xF0u) {
            if (b0 > 0xF4u) return { TOO_LARGE, i };
            if (i + 3 >= len) return { TOO_SHORT, i };
            uint8_t b1 = static_cast<uint8_t>(buf[i + 1]);
            uint8_t b2 = static_cast<uint8_t>(buf[i + 2]);
            uint8_t b3 = static_cast<uint8_t>(buf[i + 3]);
            if ((b1 & 0xC0u) != 0x80u || (b2 & 0xC0u) != 0x80u || (b3 & 0xC0u) != 0x80u) return { TOO_LONG, i };
            if (b0 == 0xF0u && b1 < 0x90u) return { OVERLONG, i };
            if (b0 == 0xF4u && b1 >= 0x90u) return { TOO_LARGE, i };
            i += 4;
        } else {
            return { HEADER_BITS, i };
        }
    }
    return { SUCCESS, len };
}

constexpr result validate_utf16_with_errors(const char16_t *buf, size_t len) noexcept {
    size_t i = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u >= 0xD800u && u <= 0xDBFFu) {
            if (i + 1 >= len) return { SURROGATE, i };
            uint16_t lo = static_cast<uint16_t>(buf[i + 1]);
            if (lo < 0xDC00u || lo > 0xDFFFu) return { SURROGATE, i };
            i += 2;
        } else if (u >= 0xDC00u && u <= 0xDFFFu) {
            return { SURROGATE, i };
        } else {
            ++i;
        }
    }
    return { SUCCESS, len };
}

constexpr bool validate_utf16(const char16_t *buf, size_t len) noexcept {
    return validate_utf16_with_errors(buf, len).error == SUCCESS;
}

constexpr size_t count_utf8(const char *buf, size_t len) noexcept {
    size_t c = 0;
    for (size_t i = 0; i < len; ++i) {
        if ((static_cast<uint8_t>(buf[i]) & 0xC0u) != 0x80u) ++c;
    }
    return c;
}

constexpr size_t count_utf16(const char16_t *buf, size_t len) noexcept {
    size_t c = 0;
    for (size_t i = 0; i < len; ++i) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u < 0xDC00u || u > 0xDFFFu) ++c;
    }
    return c;
}

template <typename CharT>
constexpr const CharT *find(const CharT *start, const CharT *end, CharT needle) noexcept {
    for (const CharT *p = start; p < end; ++p) {
        if (*p == needle) return p;
    }
    return end;
}

constexpr size_t utf8_length_from_latin1(const char *buf, size_t len) noexcept {
    size_t out = 0;
    for (size_t i = 0; i < len; ++i) {
        out += (static_cast<uint8_t>(buf[i]) < 0x80u) ? 1u : 2u;
    }
    return out;
}

constexpr size_t convert_latin1_to_utf8(const char *buf, size_t len, char *utf8_output) noexcept {
    size_t o = 0;
    for (size_t i = 0; i < len; ++i) {
        uint8_t c = static_cast<uint8_t>(buf[i]);
        if (c < 0x80u) {
            utf8_output[o++] = static_cast<char>(c);
        } else {
            utf8_output[o++] = static_cast<char>(0xC0u | (c >> 6));
            utf8_output[o++] = static_cast<char>(0x80u | (c & 0x3Fu));
        }
    }
    return o;
}

constexpr size_t latin1_length_from_utf8(const char *buf, size_t len) noexcept {
    return count_utf8(buf, len);
}

constexpr result convert_utf8_to_latin1_with_errors(const char *buf, size_t len, char *latin1_output) noexcept {
    size_t i = 0, o = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) {
            latin1_output[o++] = static_cast<char>(b0);
            ++i;
        } else if (b0 == 0xC2u || b0 == 0xC3u) {
            if (i + 1 >= len) return { TOO_SHORT, i };
            uint8_t b1 = static_cast<uint8_t>(buf[i + 1]);
            if ((b1 & 0xC0u) != 0x80u) return { TOO_LONG, i };
            latin1_output[o++] = static_cast<char>(((b0 & 0x1Fu) << 6) | (b1 & 0x3Fu));
            i += 2;
        } else {
            return { TOO_LARGE, i };
        }
    }
    return { SUCCESS, o };
}

constexpr size_t convert_valid_utf16_to_latin1(const char16_t *buf, size_t len, char *latin1_output) noexcept {
    for (size_t i = 0; i < len; ++i) {
        latin1_output[i] = static_cast<char>(static_cast<uint8_t>(buf[i]));
    }
    return len;
}

constexpr size_t convert_utf16_to_latin1(const char16_t *buf, size_t len, char *latin1_output) noexcept {
    for (size_t i = 0; i < len; ++i) {
        if (static_cast<uint16_t>(buf[i]) > 0xFFu) return 0;
        latin1_output[i] = static_cast<char>(static_cast<uint8_t>(buf[i]));
    }
    return len;
}

constexpr size_t utf8_length_from_utf16(const char16_t *buf, size_t len) noexcept {
    size_t out = 0;
    size_t i = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u < 0x80u) { out += 1; ++i; }
        else if (u < 0x800u) { out += 2; ++i; }
        else if (u >= 0xD800u && u <= 0xDBFFu && i + 1 < len) {
            uint16_t lo = static_cast<uint16_t>(buf[i + 1]);
            if (lo >= 0xDC00u && lo <= 0xDFFFu) { out += 4; i += 2; continue; }
            out += 3; ++i;
        } else { out += 3; ++i; }
    }
    return out;
}

constexpr result utf8_length_from_utf16_with_replacement(const char16_t *buf, size_t len) noexcept {
    bool replaced = false;
    size_t out = 0, i = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u < 0x80u) { out += 1; ++i; }
        else if (u < 0x800u) { out += 2; ++i; }
        else if (u >= 0xD800u && u <= 0xDBFFu) {
            if (i + 1 < len && static_cast<uint16_t>(buf[i + 1]) >= 0xDC00u && static_cast<uint16_t>(buf[i + 1]) <= 0xDFFFu) {
                out += 4; i += 2;
            } else {
                replaced = true; out += 3; ++i;
            }
        } else if (u >= 0xDC00u && u <= 0xDFFFu) {
            replaced = true; out += 3; ++i;
        } else { out += 3; ++i; }
    }
    return { replaced ? SURROGATE : SUCCESS, out };
}

constexpr result convert_utf16_to_utf8_with_errors(const char16_t *buf, size_t len, char *utf8_output) noexcept {
    size_t i = 0, o = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u < 0x80u) {
            utf8_output[o++] = static_cast<char>(u);
            ++i;
        } else if (u < 0x800u) {
            utf8_output[o++] = static_cast<char>(0xC0u | (u >> 6));
            utf8_output[o++] = static_cast<char>(0x80u | (u & 0x3Fu));
            ++i;
        } else if (u >= 0xD800u && u <= 0xDBFFu) {
            if (i + 1 >= len) return { SURROGATE, i };
            uint16_t lo = static_cast<uint16_t>(buf[i + 1]);
            if (lo < 0xDC00u || lo > 0xDFFFu) return { SURROGATE, i };
            uint32_t cp = 0x10000u + (((u - 0xD800u) << 10) | (lo - 0xDC00u));
            utf8_output[o++] = static_cast<char>(0xF0u | (cp >> 18));
            utf8_output[o++] = static_cast<char>(0x80u | ((cp >> 12) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | ((cp >> 6) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | (cp & 0x3Fu));
            i += 2;
        } else if (u >= 0xDC00u && u <= 0xDFFFu) {
            return { SURROGATE, i };
        } else {
            utf8_output[o++] = static_cast<char>(0xE0u | (u >> 12));
            utf8_output[o++] = static_cast<char>(0x80u | ((u >> 6) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | (u & 0x3Fu));
            ++i;
        }
    }
    return { SUCCESS, o };
}

constexpr size_t convert_utf16_to_utf8(const char16_t *buf, size_t len, char *utf8_output) noexcept {
    auto r = convert_utf16_to_utf8_with_errors(buf, len, utf8_output);
    return r.error == SUCCESS ? r.count : 0;
}

constexpr size_t convert_valid_utf16_to_utf8(const char16_t *buf, size_t len, char *utf8_output) noexcept {
    return convert_utf16_to_utf8(buf, len, utf8_output);
}

constexpr size_t convert_utf16_to_utf8_with_replacement(const char16_t *buf, size_t len, char *utf8_output) noexcept {
    size_t i = 0, o = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(buf[i]);
        if (u < 0x80u) {
            utf8_output[o++] = static_cast<char>(u);
            ++i;
        } else if (u < 0x800u) {
            utf8_output[o++] = static_cast<char>(0xC0u | (u >> 6));
            utf8_output[o++] = static_cast<char>(0x80u | (u & 0x3Fu));
            ++i;
        } else if (u >= 0xD800u && u <= 0xDBFFu && i + 1 < len && static_cast<uint16_t>(buf[i + 1]) >= 0xDC00u && static_cast<uint16_t>(buf[i + 1]) <= 0xDFFFu) {
            uint16_t lo = static_cast<uint16_t>(buf[i + 1]);
            uint32_t cp = 0x10000u + (((u - 0xD800u) << 10) | (lo - 0xDC00u));
            utf8_output[o++] = static_cast<char>(0xF0u | (cp >> 18));
            utf8_output[o++] = static_cast<char>(0x80u | ((cp >> 12) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | ((cp >> 6) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | (cp & 0x3Fu));
            i += 2;
        } else if (u >= 0xD800u && u <= 0xDFFFu) {
            utf8_output[o++] = static_cast<char>(0xEFu);
            utf8_output[o++] = static_cast<char>(0xBFu);
            utf8_output[o++] = static_cast<char>(0xBDu);
            ++i;
        } else {
            utf8_output[o++] = static_cast<char>(0xE0u | (u >> 12));
            utf8_output[o++] = static_cast<char>(0x80u | ((u >> 6) & 0x3Fu));
            utf8_output[o++] = static_cast<char>(0x80u | (u & 0x3Fu));
            ++i;
        }
    }
    return o;
}

constexpr void to_well_formed_utf16(const char16_t *input, size_t len, char16_t *output) noexcept {
    size_t i = 0;
    while (i < len) {
        uint16_t u = static_cast<uint16_t>(input[i]);
        if (u >= 0xD800u && u <= 0xDBFFu) {
            if (i + 1 < len && static_cast<uint16_t>(input[i + 1]) >= 0xDC00u && static_cast<uint16_t>(input[i + 1]) <= 0xDFFFu) {
                output[i] = input[i];
                output[i + 1] = input[i + 1];
                i += 2;
                continue;
            }
            output[i++] = u'\uFFFD';
        } else if (u >= 0xDC00u && u <= 0xDFFFu) {
            output[i++] = u'\uFFFD';
        } else {
            output[i] = input[i];
            ++i;
        }
    }
}

constexpr size_t utf16_length_from_utf8(const char *buf, size_t len) noexcept {
    size_t out = 0, i = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) { out += 1; ++i; }
        else if ((b0 & 0xE0u) == 0xC0u) { out += 1; i += 2; }
        else if ((b0 & 0xF0u) == 0xE0u) { out += 1; i += 3; }
        else { out += 2; i += 4; }
    }
    return out;
}

constexpr result convert_utf8_to_utf16_with_errors(const char *buf, size_t len, char16_t *utf16_output) noexcept {
    auto v = validate_utf8_with_errors(buf, len);
    if (v.error != SUCCESS) return v;
    size_t i = 0, o = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) {
            utf16_output[o++] = static_cast<char16_t>(b0);
            ++i;
        } else if ((b0 & 0xE0u) == 0xC0u) {
            uint32_t cp = ((b0 & 0x1Fu) << 6) | (static_cast<uint8_t>(buf[i + 1]) & 0x3Fu);
            utf16_output[o++] = static_cast<char16_t>(cp);
            i += 2;
        } else if ((b0 & 0xF0u) == 0xE0u) {
            uint32_t cp = ((b0 & 0x0Fu) << 12)
                | ((static_cast<uint8_t>(buf[i + 1]) & 0x3Fu) << 6)
                | (static_cast<uint8_t>(buf[i + 2]) & 0x3Fu);
            utf16_output[o++] = static_cast<char16_t>(cp);
            i += 3;
        } else {
            uint32_t cp = ((b0 & 0x07u) << 18)
                | ((static_cast<uint8_t>(buf[i + 1]) & 0x3Fu) << 12)
                | ((static_cast<uint8_t>(buf[i + 2]) & 0x3Fu) << 6)
                | (static_cast<uint8_t>(buf[i + 3]) & 0x3Fu);
            cp -= 0x10000u;
            utf16_output[o++] = static_cast<char16_t>(0xD800u | (cp >> 10));
            utf16_output[o++] = static_cast<char16_t>(0xDC00u | (cp & 0x3FFu));
            i += 4;
        }
    }
    return { SUCCESS, o };
}

constexpr result utf16_length_from_utf8_with_replacement(const char *buf, size_t len) noexcept {
    bool replaced = false;
    size_t i = 0, o = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) {
            ++o; ++i;
        } else if ((b0 & 0xE0u) == 0xC0u && b0 >= 0xC2u && i + 1 < len && (static_cast<uint8_t>(buf[i + 1]) & 0xC0u) == 0x80u) {
            ++o; i += 2;
        } else if ((b0 & 0xF0u) == 0xE0u) {
            if (i + 2 < len) {
                uint8_t b1 = static_cast<uint8_t>(buf[i + 1]);
                uint8_t b2 = static_cast<uint8_t>(buf[i + 2]);
                bool ok1 = (b1 & 0xC0u) == 0x80u && !(b0 == 0xE0u && b1 < 0xA0u) && !(b0 == 0xEDu && b1 >= 0xA0u);
                if (ok1 && (b2 & 0xC0u) == 0x80u) { ++o; i += 3; continue; }
                if (ok1) { replaced = true; ++o; i += 2; continue; }
            } else if (i + 1 < len) {
                uint8_t b1 = static_cast<uint8_t>(buf[i + 1]);
                bool ok1 = (b1 & 0xC0u) == 0x80u && !(b0 == 0xE0u && b1 < 0xA0u) && !(b0 == 0xEDu && b1 >= 0xA0u);
                if (ok1) { replaced = true; ++o; i += 2; continue; }
            }
            replaced = true; ++o; ++i;
        } else if ((b0 & 0xF8u) == 0xF0u && b0 <= 0xF4u) {
            bool ok1 = i + 1 < len && (static_cast<uint8_t>(buf[i + 1]) & 0xC0u) == 0x80u
                && !(b0 == 0xF0u && static_cast<uint8_t>(buf[i + 1]) < 0x90u)
                && !(b0 == 0xF4u && static_cast<uint8_t>(buf[i + 1]) >= 0x90u);
            bool ok2 = ok1 && i + 2 < len && (static_cast<uint8_t>(buf[i + 2]) & 0xC0u) == 0x80u;
            bool ok3 = ok2 && i + 3 < len && (static_cast<uint8_t>(buf[i + 3]) & 0xC0u) == 0x80u;
            if (ok3) { o += 2; i += 4; }
            else if (ok2) { replaced = true; ++o; i += 3; }
            else if (ok1) { replaced = true; ++o; i += 2; }
            else { replaced = true; ++o; ++i; }
        } else {
            replaced = true; ++o; ++i;
        }
    }
    return { replaced ? OTHER : SUCCESS, o };
}

constexpr size_t convert_utf8_to_utf16_with_replacement(const char *buf, size_t len, char16_t *utf16_output) noexcept {
    size_t i = 0, o = 0;
    while (i < len) {
        uint8_t b0 = static_cast<uint8_t>(buf[i]);
        if (b0 < 0x80u) {
            utf16_output[o++] = static_cast<char16_t>(b0);
            ++i;
        } else if ((b0 & 0xE0u) == 0xC0u && b0 >= 0xC2u && i + 1 < len && (static_cast<uint8_t>(buf[i + 1]) & 0xC0u) == 0x80u) {
            uint32_t cp = ((b0 & 0x1Fu) << 6) | (static_cast<uint8_t>(buf[i + 1]) & 0x3Fu);
            utf16_output[o++] = static_cast<char16_t>(cp);
            i += 2;
        } else if ((b0 & 0xF0u) == 0xE0u) {
            uint8_t b1 = (i + 1 < len) ? static_cast<uint8_t>(buf[i + 1]) : 0;
            bool ok1 = (i + 1 < len) && (b1 & 0xC0u) == 0x80u && !(b0 == 0xE0u && b1 < 0xA0u) && !(b0 == 0xEDu && b1 >= 0xA0u);
            if (ok1 && i + 2 < len && (static_cast<uint8_t>(buf[i + 2]) & 0xC0u) == 0x80u) {
                uint32_t cp = ((b0 & 0x0Fu) << 12) | ((b1 & 0x3Fu) << 6) | (static_cast<uint8_t>(buf[i + 2]) & 0x3Fu);
                utf16_output[o++] = static_cast<char16_t>(cp);
                i += 3;
            } else if (ok1) {
                utf16_output[o++] = u'\uFFFD';
                i += 2;
            } else {
                utf16_output[o++] = u'\uFFFD';
                ++i;
            }
        } else if ((b0 & 0xF8u) == 0xF0u && b0 <= 0xF4u) {
            bool ok1 = i + 1 < len && (static_cast<uint8_t>(buf[i + 1]) & 0xC0u) == 0x80u
                && !(b0 == 0xF0u && static_cast<uint8_t>(buf[i + 1]) < 0x90u)
                && !(b0 == 0xF4u && static_cast<uint8_t>(buf[i + 1]) >= 0x90u);
            bool ok2 = ok1 && i + 2 < len && (static_cast<uint8_t>(buf[i + 2]) & 0xC0u) == 0x80u;
            bool ok3 = ok2 && i + 3 < len && (static_cast<uint8_t>(buf[i + 3]) & 0xC0u) == 0x80u;
            if (ok3) {
                uint32_t cp = ((b0 & 0x07u) << 18)
                    | ((static_cast<uint8_t>(buf[i + 1]) & 0x3Fu) << 12)
                    | ((static_cast<uint8_t>(buf[i + 2]) & 0x3Fu) << 6)
                    | (static_cast<uint8_t>(buf[i + 3]) & 0x3Fu);
                cp -= 0x10000u;
                utf16_output[o++] = static_cast<char16_t>(0xD800u | (cp >> 10));
                utf16_output[o++] = static_cast<char16_t>(0xDC00u | (cp & 0x3FFu));
                i += 4;
            } else if (ok2) { utf16_output[o++] = u'\uFFFD'; i += 3; }
            else if (ok1) { utf16_output[o++] = u'\uFFFD'; i += 2; }
            else { utf16_output[o++] = u'\uFFFD'; ++i; }
        } else {
            utf16_output[o++] = u'\uFFFD';
            ++i;
        }
    }
    return o;
}

constexpr size_t convert_utf8_to_utf16_with_replacement(
    const char *buf,
    size_t len,
    char16_t *utf16_output,
    result
) noexcept {
    return convert_utf8_to_utf16_with_replacement(buf, len, utf16_output);
}

template <typename CharT>
constexpr bool _b64_is_ws(CharT c) noexcept {
    return c == CharT(' ') || c == CharT('\t') || c == CharT('\n') || c == CharT('\r') || c == CharT('\f');
}

template <typename CharT>
constexpr int _b64_val(CharT ch, base64_options options) noexcept {
    uint32_t c = static_cast<uint32_t>(ch);
    if (c >= 'A' && c <= 'Z') return static_cast<int>(c - 'A');
    if (c >= 'a' && c <= 'z') return static_cast<int>(c - 'a' + 26);
    if (c >= '0' && c <= '9') return static_cast<int>(c - '0' + 52);
    bool is_url = (static_cast<uint64_t>(options) & 1u) != 0;
    if (!is_url) {
        if (c == '+') return 62;
        if (c == '/') return 63;
    } else {
        if (c == '-') return 62;
        if (c == '_') return 63;
    }
    return -1;
}

template <typename CharT>
constexpr size_t maximal_binary_length_from_base64(const CharT *, size_t length) noexcept {
    return (length / 4) * 3 + ((length % 4) ? 3 : 0);
}

constexpr size_t base64_length_from_binary(size_t length, base64_options options = base64_default) noexcept {
    if (length == 0) return 0;
    bool is_url = (static_cast<uint64_t>(options) & 1u) != 0;
    bool rev_pad = (static_cast<uint64_t>(options) & 2u) != 0;
    bool pad = is_url ? rev_pad : !rev_pad;
    if (pad) {
        return ((length + 2) / 3) * 4;
    }
    size_t rem = length % 3;
    return (length / 3) * 4 + (rem == 0 ? 0 : (rem + 1));
}

constexpr size_t binary_to_base64(const char *input, size_t length, char *output, base64_options options = base64_default) noexcept {
    bool is_url = (static_cast<uint64_t>(options) & 1u) != 0;
    bool rev_pad = (static_cast<uint64_t>(options) & 2u) != 0;
    bool pad = is_url ? rev_pad : !rev_pad;
    const char *alpha = is_url
        ? "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
        : "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    size_t o = 0, i = 0;
    while (i + 3 <= length) {
        uint32_t v = (static_cast<uint32_t>(static_cast<uint8_t>(input[i])) << 16)
            | (static_cast<uint32_t>(static_cast<uint8_t>(input[i + 1])) << 8)
            | static_cast<uint32_t>(static_cast<uint8_t>(input[i + 2]));
        output[o++] = alpha[(v >> 18) & 63u];
        output[o++] = alpha[(v >> 12) & 63u];
        output[o++] = alpha[(v >> 6) & 63u];
        output[o++] = alpha[v & 63u];
        i += 3;
    }
    size_t rem = length - i;
    if (rem == 1) {
        uint32_t v = static_cast<uint32_t>(static_cast<uint8_t>(input[i])) << 16;
        output[o++] = alpha[(v >> 18) & 63u];
        output[o++] = alpha[(v >> 12) & 63u];
        if (pad) { output[o++] = '='; output[o++] = '='; }
    } else if (rem == 2) {
        uint32_t v = (static_cast<uint32_t>(static_cast<uint8_t>(input[i])) << 16)
            | (static_cast<uint32_t>(static_cast<uint8_t>(input[i + 1])) << 8);
        output[o++] = alpha[(v >> 18) & 63u];
        output[o++] = alpha[(v >> 12) & 63u];
        output[o++] = alpha[(v >> 6) & 63u];
        if (pad) { output[o++] = '='; }
    }
    return o;
}

template <typename CharT>
constexpr full_result _base64_decode_core(
    const CharT *input,
    size_t length,
    char *output,
    size_t max_out,
    bool has_max_out,
    base64_options options,
    last_chunk_handling_options last_chunk
) noexcept {
    size_t out_pos = 0;
    int q[4] = {0, 0, 0, 0};
    size_t q_idx[4] = {0, 0, 0, 0};
    int q_len = 0;
    size_t i = 0;
    size_t last_full_end = 0;

    while (i < length) {
        CharT c = input[i];
        if (_b64_is_ws(c)) { ++i; continue; }
        if (c == CharT('=')) break;
        int v = _b64_val(c, options);
        if (v < 0) {
            return { INVALID_BASE64_CHARACTER, i, out_pos };
        }
        q[q_len] = v;
        q_idx[q_len] = i;
        ++q_len;
        ++i;
        if (q_len == 4) {
            if (has_max_out && out_pos + 3 > max_out) {
                if (out_pos < max_out) output[out_pos++] = static_cast<char>((q[0] << 2) | (q[1] >> 4));
                if (out_pos < max_out) output[out_pos++] = static_cast<char>(((q[1] & 0xF) << 4) | (q[2] >> 2));
                return { OUTPUT_BUFFER_TOO_SMALL, q_idx[3], out_pos };
            }
            output[out_pos++] = static_cast<char>((q[0] << 2) | (q[1] >> 4));
            output[out_pos++] = static_cast<char>(((q[1] & 0xF) << 4) | (q[2] >> 2));
            output[out_pos++] = static_cast<char>(((q[2] & 0x3) << 6) | q[3]);
            q_len = 0;
            last_full_end = i;
        }
    }

    size_t eq_count = 0;
    size_t first_eq_idx = i;
    while (i < length) {
        CharT c = input[i];
        if (_b64_is_ws(c)) { ++i; continue; }
        if (c == CharT('=')) {
            if (eq_count == 0) first_eq_idx = i;
            ++eq_count;
            ++i;
            if (q_len + static_cast<int>(eq_count) == 4) {
                // Ensure only whitespace remains after a padded 4-char chunk.
                while (i < length && _b64_is_ws(input[i])) ++i;
                if (i < length) {
                    return { INVALID_BASE64_CHARACTER, i, out_pos };
                }
                break;
            }
        } else {
            return { INVALID_BASE64_CHARACTER, i, out_pos };
        }
    }

    if (q_len == 0) {
        if (eq_count > 0) return { INVALID_BASE64_CHARACTER, first_eq_idx, out_pos };
        return { SUCCESS, length, out_pos };
    }

    if (last_chunk == stop_before_partial && (q_len + static_cast<int>(eq_count) != 4)) {
        if (eq_count > 0) return { BASE64_INPUT_REMAINDER, last_full_end, out_pos };
        return { SUCCESS, last_full_end, out_pos };
    }

    if (q_len == 1) {
        return { BASE64_INPUT_REMAINDER, last_full_end, out_pos };
    }

    if (last_chunk == strict && eq_count > 0 && (q_len + static_cast<int>(eq_count) != 4)) {
        return { BASE64_INPUT_REMAINDER, i, out_pos };
    }
    if (last_chunk == strict && eq_count == 0) {
        return { BASE64_INPUT_REMAINDER, i, out_pos };
    }
    if (eq_count > 0 && (q_len + static_cast<int>(eq_count) > 4)) {
        return { INVALID_BASE64_CHARACTER, first_eq_idx, out_pos };
    }

    if (q_len == 2) {
        if (last_chunk == strict && (q[1] & 0x0F) != 0) {
            return { BASE64_EXTRA_BITS, i, out_pos };
        }
        if (has_max_out && out_pos + 1 > max_out) {
            return { OUTPUT_BUFFER_TOO_SMALL, q_idx[0], out_pos };
        }
        output[out_pos++] = static_cast<char>((q[0] << 2) | (q[1] >> 4));
    } else if (q_len == 3) {
        if (last_chunk == strict && (q[2] & 0x03) != 0) {
            return { BASE64_EXTRA_BITS, i, out_pos };
        }
        if (has_max_out && out_pos + 2 > max_out) {
            if (out_pos < max_out) output[out_pos++] = static_cast<char>((q[0] << 2) | (q[1] >> 4));
            return { OUTPUT_BUFFER_TOO_SMALL, q_idx[2], out_pos };
        }
        output[out_pos++] = static_cast<char>((q[0] << 2) | (q[1] >> 4));
        output[out_pos++] = static_cast<char>(((q[1] & 0xF) << 4) | (q[2] >> 2));
    }
    return { SUCCESS, length, out_pos };
}

template <typename CharT>
constexpr full_result base64_to_binary_details(
    const CharT *input,
    size_t length,
    char *output,
    base64_options options = base64_default,
    last_chunk_handling_options last_chunk = loose
) noexcept {
    return _base64_decode_core(input, length, output, 0, false, options, last_chunk);
}

template <typename CharT>
constexpr result base64_to_binary_safe(
    const CharT *input,
    size_t length,
    char *output,
    size_t &outlen,
    base64_options options = base64_default,
    last_chunk_handling_options last_chunk = loose,
    bool /*decode_up_to_bad_char*/ = true
) noexcept {
    auto r = _base64_decode_core(input, length, output, outlen, true, options, last_chunk);
    outlen = r.output_count;
    return { r.error, r.input_count };
}

} // namespace simdutf

#endif /* _MIND_POSIX_SIMDUTF_H */
