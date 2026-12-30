#ifndef ULOC_H
#define ULOC_H

/* First-party ICU 75.1 locale identifier & BCP-47 tag header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

#define ULOC_LANG_CAPACITY 12
#define ULOC_COUNTRY_CAPACITY 4
#define ULOC_FULLNAME_CAPACITY 157
#define ULOC_SCRIPT_CAPACITY 6

U_STABLE const char * U_EXPORT2 uloc_getDefault(void);
U_STABLE void U_EXPORT2 uloc_setDefault(const char *localeID, UErrorCode *status);

U_STABLE int32_t U_EXPORT2 uloc_getLanguage(
    const char *localeID,
    char *language,
    int32_t languageCapacity,
    UErrorCode *err);

U_STABLE int32_t U_EXPORT2 uloc_getScript(
    const char *localeID,
    char *script,
    int32_t scriptCapacity,
    UErrorCode *err);

U_STABLE int32_t U_EXPORT2 uloc_getCountry(
    const char *localeID,
    char *country,
    int32_t countryCapacity,
    UErrorCode *err);

U_STABLE int32_t U_EXPORT2 uloc_canonicalize(
    const char *localeID,
    char *name,
    int32_t nameCapacity,
    UErrorCode *err);

U_STABLE int32_t U_EXPORT2 uloc_toLanguageTag(
    const char *localeID,
    char *langtag,
    int32_t langtagCapacity,
    UBool strict,
    UErrorCode *err);

U_STABLE int32_t U_EXPORT2 uloc_forLanguageTag(
    const char *langtag,
    char *localeID,
    int32_t localeIDCapacity,
    int32_t *parsedLength,
    UErrorCode *err);

#endif /* ULOC_H */
