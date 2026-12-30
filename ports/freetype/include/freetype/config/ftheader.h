#ifndef FTHEADER_H_
#define FTHEADER_H_

/* First-party FreeType 2.13.3 macro header paths for MIND Core ports (`ports/freetype/`, 650-DEV-0011). */

#ifdef __cplusplus
#define FT_BEGIN_HEADER extern "C" {
#define FT_END_HEADER   }
#else
#define FT_BEGIN_HEADER
#define FT_END_HEADER
#endif

#ifndef FT_EXPORT
#define FT_EXPORT(x) extern x
#endif

#define FT_FREETYPE_H <freetype/freetype.h>
#define FT_TYPES_H    <freetype/fttypes.h>
#define FT_IMAGE_H    <freetype/ftimage.h>
#define FT_ERRORS_H   <freetype/fterrors.h>
#define FT_GLYPH_H    <freetype/ftglyph.h>
#define FT_OUTLINE_H  <freetype/ftoutln.h>
#define FT_SFNT_NAMES_H <freetype/freetype.h>
#define FT_TRUETYPE_TABLES_H <freetype/freetype.h>

#endif /* FTHEADER_H_ */
