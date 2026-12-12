#ifndef UBRK_H
#define UBRK_H

/* First-party ICU 75.1 UAX #14/#29 Grapheme, Word, Line & Sentence Break Iterator header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

typedef enum UBreakIteratorType {
    UBRK_CHARACTER = 0,
    UBRK_WORD = 1,
    UBRK_LINE = 2,
    UBRK_SENTENCE = 3,
    UBRK_COUNT = 4
} UBreakIteratorType;

#define UBRK_DONE ((int32_t)-1)

#define UBRK_WORD_NONE        0
#define UBRK_WORD_NONE_LIMIT  100
#define UBRK_WORD_NUMBER      100
#define UBRK_WORD_LETTER      200

#define UBRK_LINE_SOFT        0
#define UBRK_LINE_HARD        100

struct UBreakIterator;
typedef struct UBreakIterator UBreakIterator;

U_STABLE UBreakIterator * U_EXPORT2 ubrk_open(
    UBreakIteratorType type,
    const char *locale,
    const UChar *text,
    int32_t textLength,
    UErrorCode *status);

U_STABLE void U_EXPORT2 ubrk_close(UBreakIterator *bi);

U_STABLE void U_EXPORT2 ubrk_setText(
    UBreakIterator *bi,
    const UChar *text,
    int32_t textLength,
    UErrorCode *status);

U_STABLE int32_t U_EXPORT2 ubrk_first(UBreakIterator *bi);
U_STABLE int32_t U_EXPORT2 ubrk_last(UBreakIterator *bi);
U_STABLE int32_t U_EXPORT2 ubrk_next(UBreakIterator *bi);
U_STABLE int32_t U_EXPORT2 ubrk_previous(UBreakIterator *bi);
U_STABLE int32_t U_EXPORT2 ubrk_current(const UBreakIterator *bi);
U_STABLE int32_t U_EXPORT2 ubrk_following(UBreakIterator *bi, int32_t offset);
U_STABLE int32_t U_EXPORT2 ubrk_preceding(UBreakIterator *bi, int32_t offset);
U_STABLE UBool U_EXPORT2 ubrk_isBoundary(UBreakIterator *bi, int32_t offset);
U_STABLE int32_t U_EXPORT2 ubrk_getRuleStatus(UBreakIterator *bi);

#endif /* UBRK_H */
