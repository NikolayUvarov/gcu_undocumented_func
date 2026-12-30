#ifndef _FCFREETYPE_H_
#define _FCFREETYPE_H_

/* First-party Fontconfig 2.15.0 FreeType 2 query header (`ports/fontconfig/`, 650-DEV-0013). */

#include <fontconfig/fontconfig.h>
#include <ft2build.h>
#include FT_FREETYPE_H

#ifdef __cplusplus
extern "C" {
#endif

FT_UInt FcFreeTypeCharIndex(FT_Face face, FcChar32 ucs4);
FcCharSet *FcFreeTypeCharSet(FT_Face face, FcBlanks *blanks);
FcPattern *FcFreeTypeQueryFace(
    const FT_Face face,
    const FcChar8 *file,
    unsigned int id,
    FcBlanks *blanks);

#ifdef __cplusplus
}
#endif

#endif /* _FCFREETYPE_H_ */
