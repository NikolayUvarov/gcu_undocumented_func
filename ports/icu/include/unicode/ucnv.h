#ifndef UCNV_H
#define UCNV_H

/* First-party ICU 75.1 charset converter (`ucnv_*`) header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

struct UConverter;
typedef struct UConverter UConverter;

U_STABLE UConverter * U_EXPORT2 ucnv_open(const char *converterName, UErrorCode *err);
U_STABLE void U_EXPORT2 ucnv_close(UConverter *converter);
U_STABLE const char * U_EXPORT2 ucnv_getName(const UConverter *converter, UErrorCode *err);
U_STABLE void U_EXPORT2 ucnv_reset(UConverter *converter);
U_STABLE int8_t U_EXPORT2 ucnv_getMaxCharSize(const UConverter *converter);
U_STABLE int8_t U_EXPORT2 ucnv_getMinCharSize(const UConverter *converter);

U_STABLE int32_t U_EXPORT2 ucnv_toUChars(
    UConverter *cnv,
    UChar *dest,
    int32_t destCapacity,
    const char *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE int32_t U_EXPORT2 ucnv_fromUChars(
    UConverter *cnv,
    char *dest,
    int32_t destCapacity,
    const UChar *src,
    int32_t srcLength,
    UErrorCode *pErrorCode);

U_STABLE void U_EXPORT2 ucnv_toUnicode(
    UConverter *converter,
    UChar **target,
    const UChar *targetLimit,
    const char **source,
    const char *sourceLimit,
    int32_t *offsets,
    UBool flush,
    UErrorCode *err);

U_STABLE void U_EXPORT2 ucnv_fromUnicode(
    UConverter *converter,
    char **target,
    const char *targetLimit,
    const UChar **source,
    const UChar *sourceLimit,
    int32_t *offsets,
    UBool flush,
    UErrorCode *err);

#endif /* UCNV_H */
