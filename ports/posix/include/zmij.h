#ifndef _MIND_POSIX_ZMIJ_H
#define _MIND_POSIX_ZMIJ_H

#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>

namespace zmij {

struct decimal_fp {
    uint64_t significand;
    int exponent;
    bool negative;
};

template <typename T>
struct buffer_sizes {
    static constexpr size_t shortest = 32;
    static constexpr size_t fixed = 512;
};

inline constexpr size_t double_buffer_size = 32;
inline constexpr size_t float_buffer_size = 24;
inline constexpr size_t long_double_buffer_size = 64;

inline decimal_fp to_decimal(double value) noexcept {
    bool neg = std::signbit(value);
    double mag = std::fabs(value);
    if (!std::isfinite(mag) || mag == 0.0) {
        return { 0, 0, neg };
    }
    char buf[64];
    int n = ::snprintf(buf, sizeof(buf), "%.16e", mag);
    if (n <= 0) return { 0, 0, neg };
    char *epos = ::strchr(buf, 'e');
    if (!epos) epos = ::strchr(buf, 'E');
    if (!epos) return { 0, 0, neg };
    int sci_exp = 0;
    {
        const char *es = epos + 1;
        bool eneg = false;
        if (*es == '-') { eneg = true; ++es; }
        else if (*es == '+') { ++es; }
        while (*es >= '0' && *es <= '9') {
            sci_exp = sci_exp * 10 + (*es - '0');
            ++es;
        }
        if (eneg) sci_exp = -sci_exp;
    }

    // Refine to shortest round-trip decimal representation (1..=17 digits).
    char digits[20];
    int ndigits = 0;
    for (int prec = 0; prec <= 16; ++prec) {
        char probe[64];
        ::snprintf(probe, sizeof(probe), "%.*e", prec, mag);
        char *endp = nullptr;
        double back = ::strtod(probe, &endp);
        if (back == mag || prec == 16) {
            char *pe = ::strchr(probe, 'e');
            if (!pe) pe = ::strchr(probe, 'E');
            if (pe) {
                const char *es = pe + 1;
                bool eneg = false;
                sci_exp = 0;
                if (*es == '-') { eneg = true; ++es; }
                else if (*es == '+') { ++es; }
                while (*es >= '0' && *es <= '9') {
                    sci_exp = sci_exp * 10 + (*es - '0');
                    ++es;
                }
                if (eneg) sci_exp = -sci_exp;
                ndigits = 0;
                for (char *c = probe; c < pe && ndigits < 18; ++c) {
                    if (*c >= '0' && *c <= '9') digits[ndigits++] = *c;
                }
            }
            break;
        }
    }
    while (ndigits > 1 && digits[ndigits - 1] == '0') {
        --ndigits;
    }
    uint64_t sig = 0;
    for (int i = 0; i < ndigits; ++i) {
        sig = sig * 10u + static_cast<uint64_t>(digits[i] - '0');
    }
    int dec_exp = sci_exp - (ndigits - 1);
    return { sig, dec_exp, neg };
}

inline char *write(char *buffer, size_t size, double value) noexcept {
    if (!buffer || size < 8) return buffer;
    if (std::isnan(value)) {
        ::memcpy(buffer, "nan", 3);
        return buffer + 3;
    }
    if (std::isinf(value)) {
        if (std::signbit(value)) {
            ::memcpy(buffer, "-inf", 4);
            return buffer + 4;
        }
        ::memcpy(buffer, "inf", 3);
        return buffer + 3;
    }
    char *out = buffer;
    if (std::signbit(value)) {
        *out++ = '-';
        --size;
    }
    double mag = std::fabs(value);
    if (mag == 0.0) {
        *out++ = '0';
        return out;
    }
    auto fp = to_decimal(mag);
    char sig_str[24];
    int n = 0;
    uint64_t s = fp.significand;
    char rev[24];
    while (s > 0) {
        rev[n++] = static_cast<char>('0' + (s % 10u));
        s /= 10u;
    }
    for (int i = 0; i < n; ++i) sig_str[i] = rev[n - 1 - i];
    int sci_exp = fp.exponent + (n - 1);
    int written = 0;
    if (sci_exp >= -4 && sci_exp < 16) {
        int point_pos = sci_exp + 1;
        if (point_pos <= 0) {
            written = ::snprintf(out, size, "0.%0*d%.*s", -point_pos, 0, n, sig_str);
            if (-point_pos == 0) {
                written = ::snprintf(out, size, "0.%.*s", n, sig_str);
            }
        } else if (point_pos >= n) {
            written = ::snprintf(out, size, "%.*s%0*d", n, sig_str, point_pos - n, 0);
            if (point_pos == n) {
                written = ::snprintf(out, size, "%.*s", n, sig_str);
            }
        } else {
            written = ::snprintf(out, size, "%.*s.%.*s", point_pos, sig_str, n - point_pos, sig_str + point_pos);
        }
    } else if (n == 1) {
        written = ::snprintf(out, size, "%ce%+03d", sig_str[0], sci_exp);
    } else {
        written = ::snprintf(out, size, "%c.%.*se%+03d", sig_str[0], n - 1, sig_str + 1, sci_exp);
    }
    if (written <= 0 || static_cast<size_t>(written) >= size) return buffer;
    return out + written;
}

} // namespace zmij

#endif /* _MIND_POSIX_ZMIJ_H */
