#ifndef UBIDI_H
#define UBIDI_H

/* First-party ICU 75.1 UAX #9 Unicode Bidirectional Algorithm header (`ports/icu/`, 650-DEV-0012). */

#include <unicode/utypes.h>

typedef uint8_t UBiDiLevel;

#define UBIDI_DEFAULT_LTR 0xFE
#define UBIDI_DEFAULT_RTL 0xFF
#define UBIDI_MAX_EXPLICIT_LEVEL 125
#define UBIDI_LEVEL_OVERRIDE 0x80

typedef enum UBiDiDirection {
    UBIDI_LTR = 0,
    UBIDI_RTL = 1,
    UBIDI_MIXED = 2,
    UBIDI_NEUTRAL = 3
} UBiDiDirection;

#define UBIDI_DO_MIRRORING 2
#define UBIDI_REMOVE_BIDI_CONTROLS 8

struct UBiDi;
typedef struct UBiDi UBiDi;

U_STABLE UBiDi * U_EXPORT2 ubidi_open(void);
U_STABLE UBiDi * U_EXPORT2 ubidi_openSized(int32_t maxLength, int32_t maxRunCount, UErrorCode *pErrorCode);
U_STABLE void U_EXPORT2 ubidi_close(UBiDi *pBiDi);

U_STABLE void U_EXPORT2 ubidi_setPara(
    UBiDi *pBiDi,
    const UChar *text,
    int32_t length,
    UBiDiLevel paraLevel,
    UBiDiLevel *embeddingLevels,
    UErrorCode *pErrorCode);

U_STABLE UBiDiDirection U_EXPORT2 ubidi_getDirection(const UBiDi *pBiDi);
U_STABLE UBiDiLevel U_EXPORT2 ubidi_getParaLevel(const UBiDi *pBiDi);
U_STABLE int32_t U_EXPORT2 ubidi_getLength(const UBiDi *pBiDi);
U_STABLE int32_t U_EXPORT2 ubidi_getProcessedLength(const UBiDi *pBiDi);
U_STABLE int32_t U_EXPORT2 ubidi_getResultLength(const UBiDi *pBiDi);
U_STABLE UBiDiLevel U_EXPORT2 ubidi_getLevelAt(const UBiDi *pBiDi, int32_t charIndex);
U_STABLE const UBiDiLevel * U_EXPORT2 ubidi_getLevels(UBiDi *pBiDi, UErrorCode *pErrorCode);

U_STABLE void U_EXPORT2 ubidi_getLogicalRun(
    const UBiDi *pBiDi,
    int32_t logicalPosition,
    int32_t *pLogicalLimit,
    UBiDiLevel *pLevel);

U_STABLE int32_t U_EXPORT2 ubidi_countRuns(UBiDi *pBiDi, UErrorCode *pErrorCode);

U_STABLE UBiDiDirection U_EXPORT2 ubidi_getVisualRun(
    UBiDi *pBiDi,
    int32_t runIndex,
    int32_t *pLogicalStart,
    int32_t *pLength);

U_STABLE void U_EXPORT2 ubidi_reorderVisual(const UBiDiLevel *levels, int32_t length, int32_t *indexMap);

U_STABLE int32_t U_EXPORT2 ubidi_writeReordered(
    UBiDi *pBiDi,
    UChar *dest,
    int32_t destSize,
    uint16_t options,
    UErrorCode *pErrorCode);

#endif /* UBIDI_H */
