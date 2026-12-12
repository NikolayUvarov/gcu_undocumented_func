#ifndef UCHAR_H
#define UCHAR_H

/* First-party ICU 75.1 Unicode character properties header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

typedef enum UCharCategory {
    U_UNASSIGNED              = 0,
    U_GENERAL_OTHER_TYPES     = 0,
    U_UPPERCASE_LETTER        = 1,
    U_LOWERCASE_LETTER        = 2,
    U_TITLECASE_LETTER        = 3,
    U_MODIFIER_LETTER         = 4,
    U_OTHER_LETTER            = 5,
    U_NON_SPACING_MARK        = 6,
    U_ENCLOSING_MARK          = 7,
    U_COMBINING_SPACING_MARK  = 8,
    U_DECIMAL_DIGIT_NUMBER    = 9,
    U_LETTER_NUMBER           = 10,
    U_OTHER_NUMBER            = 11,
    U_SPACE_SEPARATOR         = 12,
    U_LINE_SEPARATOR          = 13,
    U_PARAGRAPH_SEPARATOR     = 14,
    U_CONTROL_CHAR            = 15,
    U_FORMAT_CHAR             = 16,
    U_PRIVATE_USE_CHAR        = 17,
    U_SURROGATE               = 18,
    U_DASH_PUNCTUATION        = 19,
    U_START_PUNCTUATION       = 20,
    U_END_PUNCTUATION         = 21,
    U_CONNECTOR_PUNCTUATION   = 22,
    U_OTHER_PUNCTUATION       = 23,
    U_MATH_SYMBOL             = 24,
    U_CURRENCY_SYMBOL         = 25,
    U_MODIFIER_SYMBOL         = 26,
    U_OTHER_SYMBOL            = 27,
    U_INITIAL_PUNCTUATION     = 28,
    U_FINAL_PUNCTUATION       = 29,
    U_CHAR_CATEGORY_COUNT
} UCharCategory;

#define U_GC_MASK(c) (1U << (c))

typedef enum UCharDirection {
    U_LEFT_TO_RIGHT              = 0,
    U_RIGHT_TO_LEFT              = 1,
    U_EUROPEAN_NUMBER            = 2,
    U_EUROPEAN_NUMBER_SEPARATOR  = 3,
    U_EUROPEAN_NUMBER_TERMINATOR = 4,
    U_ARABIC_NUMBER              = 5,
    U_COMMON_NUMBER_SEPARATOR    = 6,
    U_BLOCK_SEPARATOR            = 7,
    U_SEGMENT_SEPARATOR          = 8,
    U_WHITE_SPACE_NEUTRAL        = 9,
    U_OTHER_NEUTRAL              = 10,
    U_LEFT_TO_RIGHT_EMBEDDING    = 11,
    U_LEFT_TO_RIGHT_OVERRIDE     = 12,
    U_RIGHT_TO_LEFT_ARABIC       = 13,
    U_RIGHT_TO_LEFT_EMBEDDING    = 14,
    U_RIGHT_TO_LEFT_OVERRIDE     = 15,
    U_POP_DIRECTIONAL_FORMAT     = 16,
    U_DIR_NON_SPACING_MARK       = 17,
    U_BOUNDARY_NEUTRAL           = 18,
    U_FIRST_STRONG_ISOLATE       = 19,
    U_LEFT_TO_RIGHT_ISOLATE      = 20,
    U_RIGHT_TO_LEFT_ISOLATE      = 21,
    U_POP_DIRECTIONAL_ISOLATE    = 22,
    U_CHAR_DIRECTION_COUNT
} UCharDirection;

typedef enum UEastAsianWidth {
    U_EA_NEUTRAL   = 0,
    U_EA_AMBIGUOUS = 1,
    U_EA_HALFWIDTH = 2,
    U_EA_FULLWIDTH = 3,
    U_EA_NARROW    = 4,
    U_EA_WIDE      = 5,
    U_EA_COUNT
} UEastAsianWidth;

typedef enum UScriptCode {
    USCRIPT_INVALID_CODE = -1,
    USCRIPT_COMMON       =  0,
    USCRIPT_INHERITED    =  1,
    USCRIPT_ARABIC       =  2,
    USCRIPT_ARMENIAN     =  3,
    USCRIPT_BENGALI      =  4,
    USCRIPT_BOPOMOFO     =  5,
    USCRIPT_CHEROKEE     =  6,
    USCRIPT_COPTIC       =  7,
    USCRIPT_CYRILLIC     =  8,
    USCRIPT_DESERET      =  9,
    USCRIPT_DEVANAGARI   = 10,
    USCRIPT_ETHIOPIC     = 11,
    USCRIPT_GEORGIAN     = 12,
    USCRIPT_GOTHIC       = 13,
    USCRIPT_GREEK        = 14,
    USCRIPT_GUJARATI     = 15,
    USCRIPT_GURMUKHI     = 16,
    USCRIPT_HAN          = 17,
    USCRIPT_HANGUL       = 18,
    USCRIPT_HEBREW       = 19,
    USCRIPT_HIRAGANA     = 20,
    USCRIPT_KANNADA      = 21,
    USCRIPT_KATAKANA     = 22,
    USCRIPT_KHMER        = 23,
    USCRIPT_LAO          = 24,
    USCRIPT_LATIN        = 25,
    USCRIPT_MALAYALAM    = 26,
    USCRIPT_MONGOLIAN    = 27,
    USCRIPT_MYANMAR      = 28,
    USCRIPT_OGHAM        = 29,
    USCRIPT_OLD_ITALIC   = 30,
    USCRIPT_ORIYA        = 31,
    USCRIPT_RUNIC        = 32,
    USCRIPT_SINHALA      = 33,
    USCRIPT_SYRIAC       = 34,
    USCRIPT_TAMIL        = 35,
    USCRIPT_TELUGU       = 36,
    USCRIPT_THAANA       = 37,
    USCRIPT_THAI         = 38,
    USCRIPT_TIBETAN      = 39,
    USCRIPT_CODE_LIMIT
} UScriptCode;

typedef enum UProperty {
    UCHAR_ALPHABETIC               = 0,
    UCHAR_BINARY_START             = UCHAR_ALPHABETIC,
    UCHAR_ASCII_HEX_DIGIT          = 1,
    UCHAR_BIDI_CONTROL             = 2,
    UCHAR_BIDI_MIRRORED            = 3,
    UCHAR_DASH                     = 4,
    UCHAR_DEFAULT_IGNORABLE_CODE_POINT = 5,
    UCHAR_LOWERCASE                = 22,
    UCHAR_UPPERCASE                = 30,
    UCHAR_WHITE_SPACE              = 31,
    UCHAR_EMOJI                    = 57,

    UCHAR_BIDI_CLASS               = 0x1000,
    UCHAR_INT_START                = UCHAR_BIDI_CLASS,
    UCHAR_BLOCK                    = 0x1001,
    UCHAR_CANONICAL_COMBINING_CLASS = 0x1002,
    UCHAR_EAST_ASIAN_WIDTH         = 0x1004,
    UCHAR_GENERAL_CATEGORY         = 0x1005,
    UCHAR_LINE_BREAK               = 0x1008,
    UCHAR_SCRIPT                   = 0x100A
} UProperty;

#define U_CASE_FOLD_DEFAULT 0

U_STABLE int8_t U_EXPORT2 u_charType(UChar32 c);
U_STABLE UCharDirection U_EXPORT2 u_charDirection(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isalpha(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isdigit(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isalnum(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isspace(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isUWhiteSpace(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isupper(UChar32 c);
U_STABLE UBool U_EXPORT2 u_islower(UChar32 c);
U_STABLE UBool U_EXPORT2 u_iscntrl(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isprint(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isblank(UChar32 c);
U_STABLE UBool U_EXPORT2 u_isdefined(UChar32 c);

U_STABLE UChar32 U_EXPORT2 u_tolower(UChar32 c);
U_STABLE UChar32 U_EXPORT2 u_toupper(UChar32 c);
U_STABLE UChar32 U_EXPORT2 u_totitle(UChar32 c);
U_STABLE UChar32 U_EXPORT2 u_foldCase(UChar32 c, uint32_t options);
U_STABLE int32_t U_EXPORT2 u_charDigitValue(UChar32 c);
U_STABLE uint8_t U_EXPORT2 u_getCombiningClass(UChar32 c);
U_STABLE UChar32 U_EXPORT2 u_charMirror(UChar32 c);

U_STABLE UBool U_EXPORT2 u_hasBinaryProperty(UChar32 c, UProperty which);
U_STABLE int32_t U_EXPORT2 u_getIntPropertyValue(UChar32 c, UProperty which);
U_STABLE UScriptCode U_EXPORT2 uscript_getScript(UChar32 codepoint, UErrorCode *err);

#endif /* UCHAR_H */
