#ifndef FTERRORS_H_
#define FTERRORS_H_

/* First-party FreeType 2.13.3 error codes (`ports/freetype/`, 650-DEV-0011). */

#include <freetype/fttypes.h>

FT_BEGIN_HEADER

#define FT_Err_Ok                            0x00
#define FT_Err_Cannot_Open_Resource          0x01
#define FT_Err_Unknown_File_Format           0x02
#define FT_Err_Invalid_File_Format           0x03
#define FT_Err_Invalid_Version               0x04
#define FT_Err_Lower_Module_Version          0x05
#define FT_Err_Invalid_Argument              0x06
#define FT_Err_Unimplemented_Feature         0x07
#define FT_Err_Invalid_Table                 0x08
#define FT_Err_Invalid_Offset                0x09
#define FT_Err_Array_Too_Large               0x0A
#define FT_Err_Missing_Module                0x0B
#define FT_Err_Missing_Property              0x0C

#define FT_Err_Invalid_Glyph_Index           0x10
#define FT_Err_Invalid_Character_Code        0x11
#define FT_Err_Invalid_Glyph_Format          0x12
#define FT_Err_Cannot_Render_Glyph           0x13
#define FT_Err_Invalid_Outline               0x14
#define FT_Err_Invalid_Composite             0x15
#define FT_Err_Too_Many_Hints                0x16
#define FT_Err_Invalid_Pixel_Size            0x17

#define FT_Err_Invalid_Handle                0x20
#define FT_Err_Invalid_Library_Handle        0x21
#define FT_Err_Invalid_Driver_Handle         0x22
#define FT_Err_Invalid_Face_Handle           0x23
#define FT_Err_Invalid_Size_Handle           0x24
#define FT_Err_Invalid_Slot_Handle           0x25
#define FT_Err_Invalid_CharMap_Handle        0x26

#define FT_Err_Out_Of_Memory                 0x40
#define FT_Err_Table_Missing                 0x8E

FT_EXPORT(const char *) FT_Error_String(FT_Error error_code);

FT_END_HEADER

#endif /* FTERRORS_H_ */
