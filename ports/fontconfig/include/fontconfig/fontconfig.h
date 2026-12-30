#ifndef _FONTCONFIG_H_
#define _FONTCONFIG_H_

/* First-party Fontconfig 2.15.0 C ABI header for MIND Core ports (`ports/fontconfig/`, 650-DEV-0013). */

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

#define FC_MAJOR 2
#define FC_MINOR 15
#define FC_REVISION 0
#define FC_VERSION ((FC_MAJOR * 10000) + (FC_MINOR * 100) + (FC_REVISION))

#ifdef __cplusplus
extern "C" {
#endif

typedef unsigned char FcChar8;
typedef uint16_t      FcChar16;
typedef uint32_t      FcChar32;
typedef int           FcBool;

#define FcFalse    0
#define FcTrue     1
#define FcDontCare 2

#define FC_FAMILY           "family"
#define FC_STYLE            "style"
#define FC_SLANT            "slant"
#define FC_WEIGHT           "weight"
#define FC_SIZE             "size"
#define FC_PIXEL_SIZE       "pixelsize"
#define FC_SPACING          "spacing"
#define FC_FOUNDRY          "foundry"
#define FC_ANTIGLOBAL       "antialias"
#define FC_ANTIALIAS        "antialias"
#define FC_HINTING          "hinting"
#define FC_FILE             "file"
#define FC_INDEX            "index"
#define FC_OUTLINE          "outline"
#define FC_SCALABLE         "scalable"
#define FC_CHARSET          "charset"
#define FC_LANG             "lang"
#define FC_FONTVERSION      "fontversion"
#define FC_FULLNAME         "fullname"
#define FC_FAMILYLANG       "familylang"
#define FC_STYLELANG        "stylelang"
#define FC_FULLNAMELANG     "fullnamelang"
#define FC_WIDTH            "width"
#define FC_FONTFORMAT       "fontformat"
#define FC_POSTSCRIPT_NAME  "postscriptname"
#define FC_COLOR            "color"
#define FC_VARIABLE         "variable"

#define FC_WEIGHT_THIN        0
#define FC_WEIGHT_EXTRALIGHT  40
#define FC_WEIGHT_ULTRALIGHT  FC_WEIGHT_EXTRALIGHT
#define FC_WEIGHT_LIGHT       50
#define FC_WEIGHT_BOOK        75
#define FC_WEIGHT_REGULAR     80
#define FC_WEIGHT_NORMAL      FC_WEIGHT_REGULAR
#define FC_WEIGHT_MEDIUM      100
#define FC_WEIGHT_DEMIBOLD    180
#define FC_WEIGHT_SEMIBOLD    FC_WEIGHT_DEMIBOLD
#define FC_WEIGHT_BOLD        200
#define FC_WEIGHT_EXTRABOLD   205
#define FC_WEIGHT_BLACK       210

#define FC_SLANT_ROMAN    0
#define FC_SLANT_ITALIC   100
#define FC_SLANT_OBLIQUE  110

#define FC_WIDTH_ULTRACONDENSED 50
#define FC_WIDTH_CONDENSED      75
#define FC_WIDTH_NORMAL         100
#define FC_WIDTH_EXPANDED       125
#define FC_WIDTH_ULTRAEXPANDED  200

#define FC_PROPORTIONAL 0
#define FC_DUAL         90
#define FC_MONO         100
#define FC_CHARCELL     110

typedef enum _FcType {
    FcTypeUnknown = -1,
    FcTypeVoid = 0,
    FcTypeInteger = 1,
    FcTypeDouble = 2,
    FcTypeString = 3,
    FcTypeBool = 4,
    FcTypeMatrix = 5,
    FcTypeCharSet = 6,
    FcTypeFTFace = 7,
    FcTypeLangSet = 8,
    FcTypeRange = 9
} FcType;

typedef enum _FcMatchKind {
    FcMatchPattern = 0,
    FcMatchFont = 1,
    FcMatchScan = 2
} FcMatchKind;

typedef enum _FcResult {
    FcResultMatch = 0,
    FcResultNoMatch = 1,
    FcResultTypeMismatch = 2,
    FcResultNoId = 3,
    FcResultOutOfMemory = 4
} FcResult;

typedef enum _FcSetName {
    FcSetSystem = 0,
    FcSetApplication = 1
} FcSetName;

typedef struct _FcPattern FcPattern;
typedef struct _FcConfig  FcConfig;
typedef struct _FcCharSet FcCharSet;
typedef struct _FcLangSet FcLangSet;
typedef struct _FcBlanks  FcBlanks;

typedef struct _FcObjectSet {
    int   nobject;
    int   sobject;
    const char **objects;
} FcObjectSet;

typedef struct _FcFontSet {
    int        nfont;
    int        sfont;
    FcPattern **fonts;
} FcFontSet;

int FcGetVersion(void);
FcBool FcInit(void);
void FcFini(void);
FcBool FcInitReinitialize(void);
FcConfig *FcInitLoadConfig(void);
FcConfig *FcInitLoadConfigAndFonts(void);

FcConfig *FcConfigCreate(void);
FcConfig *FcConfigReference(FcConfig *config);
void FcConfigDestroy(FcConfig *config);
FcBool FcConfigSetCurrent(FcConfig *config);
FcConfig *FcConfigGetCurrent(void);

FcBool FcConfigParseAndLoad(FcConfig *config, const FcChar8 *file, FcBool complain);
FcBool FcConfigParseAndLoadFromMemory(FcConfig *config, const FcChar8 *buffer, FcBool complain);
FcBool FcConfigAppFontAddFile(FcConfig *config, const FcChar8 *file);
FcBool FcConfigAppFontAddDir(FcConfig *config, const FcChar8 *dir);
void FcConfigAppFontClear(FcConfig *config);
FcFontSet *FcConfigGetFonts(FcConfig *config, FcSetName set);

FcBool FcConfigSubstitute(FcConfig *config, FcPattern *p, FcMatchKind kind);
void FcDefaultSubstitute(FcPattern *pattern);

FcPattern *FcPatternCreate(void);
FcPattern *FcPatternDuplicate(const FcPattern *p);
void FcPatternReference(FcPattern *p);
void FcPatternDestroy(FcPattern *p);
FcBool FcPatternDel(FcPattern *p, const char *object);

FcBool FcPatternAddInteger(FcPattern *p, const char *object, int i);
FcBool FcPatternAddDouble(FcPattern *p, const char *object, double d);
FcBool FcPatternAddString(FcPattern *p, const char *object, const FcChar8 *s);
FcBool FcPatternAddBool(FcPattern *p, const char *object, FcBool b);
FcBool FcPatternAddCharSet(FcPattern *p, const char *object, const FcCharSet *c);

FcResult FcPatternGetInteger(const FcPattern *p, const char *object, int n, int *i);
FcResult FcPatternGetDouble(const FcPattern *p, const char *object, int n, double *d);
FcResult FcPatternGetString(const FcPattern *p, const char *object, int n, FcChar8 **s);
FcResult FcPatternGetBool(const FcPattern *p, const char *object, int n, FcBool *b);
FcResult FcPatternGetCharSet(const FcPattern *p, const char *object, int n, FcCharSet **c);

FcPattern *FcNameParse(const FcChar8 *name);
FcChar8 *FcNameUnparse(FcPattern *pat);

FcCharSet *FcCharSetCreate(void);
void FcCharSetDestroy(FcCharSet *fcs);
FcCharSet *FcCharSetCopy(FcCharSet *src);
FcBool FcCharSetAddChar(FcCharSet *fcs, FcChar32 ucs4);
FcBool FcCharSetHasChar(const FcCharSet *fcs, FcChar32 ucs4);
FcChar32 FcCharSetCount(const FcCharSet *a);
FcChar32 FcCharSetSubtractCount(const FcCharSet *a, const FcCharSet *b);

FcObjectSet *FcObjectSetCreate(void);
FcBool FcObjectSetAdd(FcObjectSet *os, const char *object);
void FcObjectSetDestroy(FcObjectSet *os);
FcObjectSet *FcObjectSetBuild(const char *first, ...);

FcFontSet *FcFontSetCreate(void);
FcBool FcFontSetAdd(FcFontSet *s, FcPattern *font);
void FcFontSetDestroy(FcFontSet *s);

FcFontSet *FcFontList(FcConfig *config, FcPattern *p, FcObjectSet *os);
FcPattern *FcFontMatch(FcConfig *config, FcPattern *p, FcResult *result);
FcFontSet *FcFontSort(
    FcConfig *config,
    FcPattern *p,
    FcBool trim,
    FcCharSet **csp,
    FcResult *result);

#ifdef __cplusplus
}
#endif

#endif /* _FONTCONFIG_H_ */
