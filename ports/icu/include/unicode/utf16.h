#ifndef UTF16_H
#define UTF16_H

/* First-party ICU 75.1 UTF-16 code-unit macros (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

#define U16_IS_SINGLE(c)        (((c) & 0xF800) != 0xD800)
#define U16_IS_SURROGATE(c)     (((c) & 0xF800) == 0xD800)
#define U16_IS_SURROGATE_LEAD(c) (((c) & 0x0400) == 0)
#define U16_IS_LEAD(c)          (((c) & 0xFC00) == 0xD800)
#define U16_IS_TRAIL(c)         (((c) & 0xFC00) == 0xDC00)

#define U16_SURROGATE_OFFSET    ((0xD800 << 10UL) + 0xDC00 - 0x10000)
#define U16_GET_SUPPLEMENTARY(lead, trail) \
    (((UChar32)(lead) << 10UL) + (UChar32)(trail) - U16_SURROGATE_OFFSET)

#define U16_LEAD(supplementary)  ((UChar)(((supplementary) >> 10) + 0xD7C0))
#define U16_TRAIL(supplementary) ((UChar)(((supplementary) & 0x3FF) | 0xDC00))

#define U16_LENGTH(c) ((uint32_t)(c) <= 0xFFFF ? 1 : 2)
#define U16_MAX_LENGTH 2

#define U16_NEXT(s, i, length, c) do { \
    (c) = (s)[(i)++]; \
    if (U16_IS_LEAD(c)) { \
        uint16_t __c2; \
        if ((i) != (length) && U16_IS_TRAIL(__c2 = (s)[(i)])) { \
            ++(i); \
            (c) = U16_GET_SUPPLEMENTARY((c), __c2); \
        } \
    } \
} while (0)

#define U16_APPEND_UNSAFE(s, i, c) do { \
    if ((uint32_t)(c) <= 0xFFFF) { \
        (s)[(i)++] = (UChar)(c); \
    } else { \
        (s)[(i)++] = (UChar)(((c) >> 10) + 0xD7C0); \
        (s)[(i)++] = (UChar)(((c) & 0x3FF) | 0xDC00); \
    } \
} while (0)

#endif /* UTF16_H */
