#ifndef _MIND_POSIX_FAST_FLOAT_H
#define _MIND_POSIX_FAST_FLOAT_H

#include <charconv>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <limits>
#include <system_error>
#include <type_traits>

namespace fast_float {

enum chars_format : uint32_t {
    scientific         = 1u << 0,
    fixed              = 1u << 2,
    hex                = 1u << 3,
    general            = fixed | scientific,
    allow_leading_plus = 1u << 4,
    skip_white_space   = 1u << 5,
    no_infnan          = 1u << 6,
};

constexpr chars_format operator|(chars_format a, chars_format b) noexcept {
    return static_cast<chars_format>(static_cast<uint32_t>(a) | static_cast<uint32_t>(b));
}
constexpr chars_format operator&(chars_format a, chars_format b) noexcept {
    return static_cast<chars_format>(static_cast<uint32_t>(a) & static_cast<uint32_t>(b));
}
constexpr chars_format &operator|=(chars_format &a, chars_format b) noexcept {
    a = a | b;
    return a;
}

template <typename UC>
struct parse_options_t {
    constexpr explicit parse_options_t(
        chars_format fmt = chars_format::general,
        UC dot = UC('.'),
        int b = 10
    ) noexcept : format(fmt), decimal_point(dot), base(b) {}

    chars_format format;
    UC decimal_point;
    int base;
};
using parse_options = parse_options_t<char>;

template <typename UC>
struct from_chars_result_t {
    const UC *ptr;
    std::errc ec;
};
using from_chars_result = from_chars_result_t<char>;

template <typename UC>
constexpr int _digit_val(UC ch, int base) noexcept {
    uint32_t c = static_cast<uint32_t>(ch);
    int d = -1;
    if (c >= '0' && c <= '9') d = static_cast<int>(c - '0');
    else if (c >= 'a' && c <= 'z') d = static_cast<int>(c - 'a' + 10);
    else if (c >= 'A' && c <= 'Z') d = static_cast<int>(c - 'A' + 10);
    return (d >= 0 && d < base) ? d : -1;
}

template <typename UC, typename T> requires (std::is_integral_v<T>)
constexpr from_chars_result_t<UC> from_chars_advanced(
    const UC *first,
    const UC *last,
    T &value,
    parse_options_t<UC> options
) noexcept {
    const UC *p = first;
    if ((options.format & chars_format::skip_white_space) != 0) {
        while (p < last && (*p == UC(' ') || *p == UC('\t') || *p == UC('\n') || *p == UC('\r'))) ++p;
    }
    if (p >= last) return { first, std::errc::invalid_argument };

    bool neg = false;
    if constexpr (std::is_signed_v<T>) {
        if (*p == UC('-')) {
            neg = true;
            ++p;
        } else if (*p == UC('+') && (options.format & chars_format::allow_leading_plus) != 0) {
            ++p;
        }
    } else {
        if (*p == UC('+') && (options.format & chars_format::allow_leading_plus) != 0) {
            ++p;
        }
    }

    int base = options.base;
    if (base < 2 || base > 36) return { first, std::errc::invalid_argument };
    if (p >= last || _digit_val(*p, base) < 0) return { first, std::errc::invalid_argument };

    using U = std::make_unsigned_t<T>;
    U max_mag = std::numeric_limits<U>::max();
    if constexpr (std::is_signed_v<T>) {
        U pos_max = static_cast<U>(std::numeric_limits<T>::max());
        max_mag = neg ? (pos_max + 1u) : pos_max;
    }

    U acc = 0;
    bool overflow = false;
    while (p < last) {
        int d = _digit_val(*p, base);
        if (d < 0) break;
        if (!overflow) {
            U ub = static_cast<U>(base);
            U ud = static_cast<U>(d);
            if (acc > (max_mag - ud) / ub) {
                overflow = true;
            } else {
                acc = acc * ub + ud;
            }
        }
        ++p;
    }

    if (overflow) return { p, std::errc::result_out_of_range };
    if constexpr (std::is_signed_v<T>) {
        if (neg) {
            U pos_max = static_cast<U>(std::numeric_limits<T>::max());
            value = (acc == pos_max + 1u) ? std::numeric_limits<T>::min() : static_cast<T>(-static_cast<T>(acc));
        } else {
            value = static_cast<T>(acc);
        }
    } else {
        value = acc;
    }
    return { p, std::errc{} };
}

template <typename UC, typename T> requires (std::is_floating_point_v<T>)
inline from_chars_result_t<UC> from_chars_advanced(
    const UC *first,
    const UC *last,
    T &value,
    parse_options_t<UC> options
) noexcept {
    char buf[512];
    size_t len = 0;
    const UC *p = first;
    if ((options.format & chars_format::skip_white_space) != 0) {
        while (p < last && (*p == UC(' ') || *p == UC('\t') || *p == UC('\n') || *p == UC('\r'))) ++p;
    }
    const UC *start = p;
    if (p >= last) return { first, std::errc::invalid_argument };

    if (*p == UC('+')) {
        if ((options.format & chars_format::allow_leading_plus) == 0) {
            return { first, std::errc::invalid_argument };
        }
        buf[len++] = '+';
        ++p;
    } else if (*p == UC('-')) {
        buf[len++] = '-';
        ++p;
    }

    if (p >= last) return { first, std::errc::invalid_argument };

    // Reject hex floats unless hex format is allowed.
    if ((options.format & chars_format::hex) == 0 && (p + 1 < last) && *p == UC('0') && (p[1] == UC('x') || p[1] == UC('X'))) {
        value = static_cast<T>(buf[0] == '-' ? -0.0 : 0.0);
        return { p + 1, std::errc{} };
    }

    // Reject inf/nan when no_infnan is set.
    if ((options.format & chars_format::no_infnan) != 0) {
        uint32_t c0 = static_cast<uint32_t>(*p) | 0x20u;
        if (c0 == 'i' || c0 == 'n') {
            return { first, std::errc::invalid_argument };
        }
    }

    const UC *scan = p;
    while (scan < last && len + 1 < sizeof(buf)) {
        uint32_t ch = static_cast<uint32_t>(*scan);
        if (ch == static_cast<uint32_t>(options.decimal_point)) {
            buf[len++] = '.';
        } else if (ch >= 0x21 && ch <= 0x7e) {
            buf[len++] = static_cast<char>(ch);
        } else {
            break;
        }
        ++scan;
    }
    buf[len] = '\0';

    // Reject leading whitespace that strtod would skip if skip_white_space was off.
    if (buf[0] == ' ' || buf[0] == '\t') return { first, std::errc::invalid_argument };

    errno = 0;
    char *endp = nullptr;
    double parsed = ::strtod(buf, &endp);
    if (!endp || endp == buf || (endp == buf + 1 && (buf[0] == '+' || buf[0] == '-'))) {
        return { first, std::errc::invalid_argument };
    }
    size_t consumed_ascii = static_cast<size_t>(endp - buf);
    const UC *out_ptr = start + consumed_ascii;
    T cast_val = static_cast<T>(parsed);
    if (errno == ERANGE || (std::isfinite(parsed) && !std::isfinite(static_cast<double>(cast_val)))) {
        value = cast_val;
        return { out_ptr, std::errc::result_out_of_range };
    }
    value = cast_val;
    return { out_ptr, std::errc{} };
}

template <typename UC, typename T>
constexpr from_chars_result_t<UC> from_chars(
    const UC *first,
    const UC *last,
    T &value,
    chars_format fmt = chars_format::general
) noexcept {
    return from_chars_advanced(first, last, value, parse_options_t<UC>(fmt));
}

} // namespace fast_float

#endif /* _MIND_POSIX_FAST_FLOAT_H */
