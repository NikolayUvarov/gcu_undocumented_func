#ifndef FTIMAGE_H_
#define FTIMAGE_H_

/* First-party FreeType 2.13.3 bitmap & outline types (`ports/freetype/`, 650-DEV-0011). */

#include <freetype/fttypes.h>

FT_BEGIN_HEADER

typedef signed long FT_Pos;

typedef struct FT_Vector_ {
    FT_Pos x;
    FT_Pos y;
} FT_Vector;

typedef struct FT_BBox_ {
    FT_Pos xMin, yMin;
    FT_Pos xMax, yMax;
} FT_BBox;

typedef enum FT_Pixel_Mode_ {
    FT_PIXEL_MODE_NONE = 0,
    FT_PIXEL_MODE_MONO = 1,
    FT_PIXEL_MODE_GRAY = 2,
    FT_PIXEL_MODE_GRAY2 = 3,
    FT_PIXEL_MODE_GRAY4 = 4,
    FT_PIXEL_MODE_LCD = 5,
    FT_PIXEL_MODE_LCD_V = 6,
    FT_PIXEL_MODE_BGRA = 7,
    FT_PIXEL_MODE_MAX
} FT_Pixel_Mode;

typedef struct FT_Bitmap_ {
    unsigned int rows;
    unsigned int width;
    int pitch;
    unsigned char *buffer;
    unsigned short num_grays;
    unsigned char pixel_mode;
    unsigned char palette_mode;
    void *palette;
} FT_Bitmap;

typedef struct FT_Outline_ {
    short n_contours;
    short n_points;
    FT_Vector *points;
    char *tags;
    short *contours;
    int flags;
} FT_Outline;

#define FT_OUTLINE_NONE            0x0
#define FT_OUTLINE_OWNER           0x1
#define FT_OUTLINE_EVEN_ODD_FILL   0x2
#define FT_OUTLINE_REVERSE_FILL    0x4

#define FT_CURVE_TAG(flag)         ((flag) & 0x03)
#define FT_CURVE_TAG_ON            0x01
#define FT_CURVE_TAG_CONIC         0x00
#define FT_CURVE_TAG_CUBIC         0x02

typedef int (*FT_Outline_MoveToFunc)(const FT_Vector *to, void *user);
typedef int (*FT_Outline_LineToFunc)(const FT_Vector *to, void *user);
typedef int (*FT_Outline_ConicToFunc)(const FT_Vector *control, const FT_Vector *to, void *user);
typedef int (*FT_Outline_CubicToFunc)(
    const FT_Vector *control1,
    const FT_Vector *control2,
    const FT_Vector *to,
    void *user);

typedef struct FT_Outline_Funcs_ {
    FT_Outline_MoveToFunc move_to;
    FT_Outline_LineToFunc line_to;
    FT_Outline_ConicToFunc conic_to;
    FT_Outline_CubicToFunc cubic_to;
    int shift;
    FT_Pos delta;
} FT_Outline_Funcs;

typedef enum FT_Glyph_Format_ {
    FT_GLYPH_FORMAT_NONE      = 0,
    FT_GLYPH_FORMAT_COMPOSITE = 0x636F6D70, /* 'comp' */
    FT_GLYPH_FORMAT_BITMAP    = 0x62697473, /* 'bits' */
    FT_GLYPH_FORMAT_OUTLINE   = 0x6F75746C, /* 'outl' */
    FT_GLYPH_FORMAT_PLOTTER   = 0x706C6F74  /* 'plot' */
} FT_Glyph_Format;

FT_END_HEADER

#endif /* FTIMAGE_H_ */
