#ifndef USTRING_H
#define USTRING_H

/* First-party ICU 75.1 UTF-16 string & UTF-8/UTF-32 conversion header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

U_STABLE int32_t U_EXPORT2 u_strlen(const UChar *s);
U_STABLE UChar * U_EXPORT2 u_strcpy(UChar *dst, const UChar *src);
U_STABLE UChar * U_EXPORT2 u_strncpy(UChar *dst, const UChar *src, int32_t n);
U_STABLE int32_t U_EXPORT2 u_strcmp(const UChar *s1, const UChar *s2);
U_STABLE int32_t U_EXPORT2 u_strncmp(const UChar *s1, const UChar *s2, int32_t n);
U_STABLE UChar * U_EXPORT2 u_strchr(const UChar *s, UChar c);
U_STABLE UChar * U_EXPORT2 u_memcpy(UChar *dest, const UChar *src, int32_t count);
U_STABLE UChar * U_EXPORT2 u_memmove(UChar *dest, const UChar *src, int32_t count);
U_STABLE UChar * U_EXPORT2 u_memset(UChar *dest, UChar c, int32_t count);
U_STABLE int32_t U_EXPORT2 u_memcmp(const UChar *buf1, const UChar *buf2, int32_t count);

U_STABLE UChar * U_EXPORT2 u_strFromUTF8(
    UChar *dest,
    int32_t destCapacity,
    int32_t *pDestLength,
    const char *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE char * U_EXPORT2 u_strToUTF8(
    char *dest,
    int32_t destCapacity,
    int32_t *pDestLength,
    const UChar *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE UChar * U_EXPORT2 u_strFromUTF32(
    UChar *dest,
    int32_t destCapacity,
    int32_t *pDestLength,
    const UChar32 *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE UChar32 * U_EXPORT2 u_strToUTF32(
    UChar32 *dest,
    int32_t destCapacity,
    int32_t *pDestLength,
    const UChar *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE int32_t U_EXPORT2 u_strToLower(
    UChar *dest,
    int32_t destCapacity,
    const UChar *src,
    int32_t srcLength,
    const char *locale,
    UErrorCode *pErrorCode);

U_STABLE int32_t U_EXPORT2 u_strToUpper(
    UChar *dest,
    int32_t destCapacity,
    const UChar *src,
    int32_t srcLength,
    const char *locale,
    UErrorCode *pErrorCode);

U_STABLE int32_t U_EXPORT2 u_strFoldCase(
    UChar *dest,
    int32_t destCapacity,
    const UChar *src,
    int32_t srcLength,
    uint32_t options,
    UErrorCode *pErrorCode);

#endif /* USTRING_H */
