#ifndef UTF8_H
#define UTF8_H

/* First-party ICU 75.1 UTF-8 code-unit macros & helpers (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

#define U8_IS_SINGLE(c) (((c) & 0x80) == 0)
#define U8_IS_LEAD(c)   ((uint8_t)((c) - 0xC2) <= 0x32)
#define U8_IS_TRAIL(c)  ((int8_t)(c) < -0x40)

#define U8_LENGTH(c) \
    ((uint32_t)(c) <= 0x7F ? 1 : \
        ((uint32_t)(c) <= 0x7FF ? 2 : \
            ((uint32_t)(c) <= 0xD7FF ? 3 : \
                ((uint32_t)(c) <= 0xDFFF || (uint32_t)(c) > 0x10FFFF ? 0 : \
                    ((uint32_t)(c) <= 0xFFFF ? 3 : 4)))))

#define U8_MAX_LENGTH 4

U_STABLE UChar32 U_EXPORT2 utf8_nextCharSafeBody(
    const uint8_t *s,
    int32_t *pi,
    int32_t length,
    UChar32 c,
    UBool strict);

#define U8_NEXT(s, i, length, c) do { \
    (c) = (uint8_t)(s)[(i)++]; \
    if (!U8_IS_SINGLE(c)) { \
        (c) = utf8_nextCharSafeBody((const uint8_t *)(s), &(i), (length), (c), FALSE); \
    } \
} while (0)

#define U8_APPEND_UNSAFE(s, i, c) do { \
    uint32_t __uc = (uint32_t)(c); \
    if (__uc <= 0x7F) { \
        (s)[(i)++] = (uint8_t)__uc; \
    } else { \
        if (__uc <= 0x7FF) { \
            (s)[(i)++] = (uint8_t)((__uc >> 6) | 0xC0); \
        } else { \
            if (__uc <= 0xFFFF) { \
                (s)[(i)++] = (uint8_t)((__uc >> 12) | 0xE0); \
            } else { \
                (s)[(i)++] = (uint8_t)((__uc >> 18) | 0xF0); \
                (s)[(i)++] = (uint8_t)(((__uc >> 12) & 0x3F) | 0x80); \
            } \
            (s)[(i)++] = (uint8_t)(((__uc >> 6) & 0x3F) | 0x80); \
        } \
        (s)[(i)++] = (uint8_t)((__uc & 0x3F) | 0x80); \
    } \
} while (0)

#endif /* UTF8_H */
