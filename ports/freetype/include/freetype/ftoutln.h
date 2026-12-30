#ifndef FTOUTLN_H_
#define FTOUTLN_H_

/* First-party FreeType 2.13.3 outline processing header (`ports/freetype/`, 650-DEV-0011). */

#include <freetype/freetype.h>

FT_BEGIN_HEADER

FT_EXPORT(FT_Error) FT_Outline_Decompose(
    FT_Outline *outline,
    const FT_Outline_Funcs *func_interface,
    void *user);

FT_EXPORT(void) FT_Outline_Get_CBox(const FT_Outline *outline, FT_BBox *acbox);
FT_EXPORT(void) FT_Outline_Translate(const FT_Outline *outline, FT_Pos xOffset, FT_Pos yOffset);
FT_EXPORT(void) FT_Outline_Transform(const FT_Outline *outline, const FT_Matrix *matrix);

FT_END_HEADER

#endif /* FTOUTLN_H_ */
