#ifndef UTYPES_H
#define UTYPES_H

/* First-party ICU 75.1 base types & error codes header for MIND Core ports (`ports/icu/`, 650-DEV-0012). */

#include <stddef.h>
#include <stdint.h>
#include <unicode/uvernum.h>

#ifdef __cplusplus
#define U_CAPI extern "C"
#define U_CFUNC extern "C"
typedef char16_t UChar;
#else
#define U_CAPI extern
#define U_CFUNC extern
typedef uint16_t UChar;
#endif

#define U_STABLE U_CAPI
#define U_DRAFT  U_CAPI
#define U_EXPORT2

typedef int32_t UChar32;
typedef int8_t  UBool;

#ifndef TRUE
#define TRUE  ((UBool)1)
#endif
#ifndef FALSE
#define FALSE ((UBool)0)
#endif

#define U_SENTINEL (-1)

typedef enum UErrorCode {
    U_USING_FALLBACK_WARNING  = -128,
    U_ERROR_WARNING_START     = -128,
    U_USING_DEFAULT_WARNING   = -127,
    U_STRING_NOT_TERMINATED_WARNING = -124,
    U_SORT_KEY_TOO_SHORT_WARNING = -123,
    U_AMBIGUOUS_ALIAS_WARNING = -122,

    U_ZERO_ERROR              =  0,

    U_ILLEGAL_ARGUMENT_ERROR  =  1,
    U_MISSING_RESOURCE_ERROR  =  2,
    U_INVALID_FORMAT_ERROR    =  3,
    U_FILE_ACCESS_ERROR       =  4,
    U_INTERNAL_PROGRAM_ERROR  =  5,
    U_MESSAGE_PARSE_ERROR     =  6,
    U_MEMORY_ALLOCATION_ERROR =  7,
    U_INDEX_OUTOFBOUNDS_ERROR =  8,
    U_PARSE_ERROR             =  9,
    U_INVALID_CHAR_FOUND      = 10,
    U_TRUNCATED_CHAR_FOUND    = 11,
    U_ILLEGAL_CHAR_FOUND      = 12,
    U_INVALID_TABLE_FORMAT    = 13,
    U_INVALID_TABLE_FILE      = 14,
    U_BUFFER_OVERFLOW_ERROR   = 15,
    U_UNSUPPORTED_ERROR       = 16,
    U_RESOURCE_TYPE_MISMATCH  = 17,
    U_ILLEGAL_ESCAPE_SEQUENCE = 18,
    U_UNSUPPORTED_ESCAPE_SEQUENCE = 19,
    U_NO_SPACE_AVAILABLE      = 20,
    U_CE_NOT_FOUND_ERROR      = 21,
    U_PRIMARY_TOO_LONG_ERROR  = 22,
    U_STATE_TOO_OLD_ERROR     = 23,
    U_TOO_MANY_ALIASES_ERROR  = 24,
    U_ENUM_OUT_OF_SYNC_ERROR  = 25,
    U_INVARIANT_CONVERSION_ERROR = 26,
    U_INVALID_STATE_ERROR     = 27,
    U_STANDARD_ERROR_LIMIT
} UErrorCode;

#ifdef __cplusplus
static inline UBool U_SUCCESS(UErrorCode code) { return (UBool)(code <= U_ZERO_ERROR); }
static inline UBool U_FAILURE(UErrorCode code) { return (UBool)(code > U_ZERO_ERROR); }
#else
#define U_SUCCESS(x) ((x) <= U_ZERO_ERROR)
#define U_FAILURE(x) ((x) > U_ZERO_ERROR)
#endif

U_STABLE const char * U_EXPORT2 u_errorName(UErrorCode code);

#endif /* UTYPES_H */
