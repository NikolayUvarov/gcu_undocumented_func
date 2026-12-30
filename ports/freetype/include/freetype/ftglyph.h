#ifndef FTGLYPH_H_
#define FTGLYPH_H_

/* First-party FreeType 2.13.3 standalone glyph objects header (`ports/freetype/`, 650-DEV-0011). */

#include <freetype/freetype.h>

FT_BEGIN_HEADER

typedef struct FT_GlyphRec_ *FT_Glyph;
typedef struct FT_BitmapGlyphRec_ *FT_BitmapGlyph;
typedef struct FT_OutlineGlyphRec_ *FT_OutlineGlyph;

typedef struct FT_GlyphRec_ {
    FT_Library library;
    const void *clazz;
    FT_Glyph_Format format;
    FT_Vector advance;
} FT_GlyphRec;

typedef struct FT_BitmapGlyphRec_ {
    FT_GlyphRec root;
    FT_Int left;
    FT_Int top;
    FT_Bitmap bitmap;
} FT_BitmapGlyphRec;

typedef struct FT_OutlineGlyphRec_ {
    FT_GlyphRec root;
    FT_Outline outline;
} FT_OutlineGlyphRec;

FT_EXPORT(FT_Error) FT_Get_Glyph(FT_GlyphSlot slot, FT_Glyph *aglyph);
FT_EXPORT(FT_Error) FT_Glyph_To_Bitmap(
    FT_Glyph *the_glyph,
    FT_Render_Mode render_mode,
    FT_Vector *origin,
    FT_Bool destroy);
FT_EXPORT(void) FT_Done_Glyph(FT_Glyph glyph);

FT_END_HEADER

#endif /* FTGLYPH_H_ */
