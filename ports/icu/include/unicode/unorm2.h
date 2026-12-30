#ifndef UNORM2_H
#define UNORM2_H

/* First-party ICU 75.1 Unicode Normalization (NFC / NFD / NFKC / NFKD) header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

typedef enum UNormalization2Mode {
    UNORM2_COMPOSE = 0,
    UNORM2_DECOMPOSE = 1,
    UNORM2_FCD = 2,
    UNORM2_COMPOSE_CONTIGUOUS = 3
} UNormalization2Mode;

typedef enum UNormalizationCheckResult {
    UNORM_NO = 0,
    UNORM_YES = 1,
    UNORM_MAYBE = 2
} UNormalizationCheckResult;

struct UNormalizer2;
typedef struct UNormalizer2 UNormalizer2;

U_STABLE const UNormalizer2 * U_EXPORT2 unorm2_getNFCInstance(UErrorCode *pErrorCode);
U_STABLE const UNormalizer2 * U_EXPORT2 unorm2_getNFDInstance(UErrorCode *pErrorCode);
U_STABLE const UNormalizer2 * U_EXPORT2 unorm2_getNFKCInstance(UErrorCode *pErrorCode);
U_STABLE const UNormalizer2 * U_EXPORT2 unorm2_getNFKDInstance(UErrorCode *pErrorCode);
U_STABLE const UNormalizer2 * U_EXPORT2 unorm2_getInstance(
    const char *packageName,
    const char *name,
    UNormalization2Mode mode,
    UErrorCode *pErrorCode);
U_STABLE void U_EXPORT2 unorm2_close(UNormalizer2 *norm2);

U_STABLE int32_t U_EXPORT2 unorm2_normalize(
    const UNormalizer2 *norm2,
    const UChar *src,
    int32_t length,
    UChar *dest,
    int32_t capacity,
    UErrorCode *pErrorCode);

U_STABLE UBool U_EXPORT2 unorm2_isNormalized(
    const UNormalizer2 *norm2,
    const UChar *s,
    int32_t length,
    UErrorCode *pErrorCode);

U_STABLE UNormalizationCheckResult U_EXPORT2 unorm2_quickCheck(
    const UNormalizer2 *norm2,
    const UChar *s,
    int32_t length,
    UErrorCode *pErrorCode);

U_STABLE UChar32 U_EXPORT2 unorm2_composePair(const UNormalizer2 *norm2, UChar32 a, UChar32 b);
U_STABLE uint8_t U_EXPORT2 unorm2_getCombiningClass(const UNormalizer2 *norm2, UChar32 c);

#endif /* UNORM2_H */
