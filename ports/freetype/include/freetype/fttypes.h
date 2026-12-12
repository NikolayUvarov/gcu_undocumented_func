#ifndef FTTYPES_H_
#define FTTYPES_H_

/* First-party FreeType 2.13.3 scalar & matrix types (`ports/freetype/`, 650-DEV-0011). */

#include <stddef.h>
#include <stdint.h>
#include <freetype/config/ftheader.h>

FT_BEGIN_HEADER

typedef unsigned char  FT_Bool;
typedef signed short   FT_FWord;
typedef unsigned short FT_UFWord;
typedef signed char    FT_Char;
typedef unsigned char  FT_Byte;
typedef const FT_Byte *FT_Bytes;
typedef uint32_t       FT_Tag;
typedef char           FT_String;
typedef signed short   FT_Short;
typedef unsigned short FT_UShort;
typedef signed int     FT_Int;
typedef unsigned int   FT_UInt;
typedef int16_t        FT_Int16;
typedef uint16_t       FT_UInt16;
typedef int32_t        FT_Int32;
typedef uint32_t       FT_UInt32;
typedef int64_t        FT_Int64;
typedef uint64_t       FT_UInt64;
typedef signed long    FT_Long;
typedef unsigned long  FT_ULong;
typedef signed short   FT_F2Dot14;
typedef signed long    FT_F26Dot6;
typedef signed long    FT_Fixed;
typedef int            FT_Error;
typedef void          *FT_Pointer;
typedef size_t         FT_Offset;

#define FT_MAKE_TAG(_x1, _x2, _x3, _x4) \
    ((FT_Tag)(((FT_ULong)(FT_Byte)(_x1) << 24) | \
              ((FT_ULong)(FT_Byte)(_x2) << 16) | \
              ((FT_ULong)(FT_Byte)(_x3) << 8)  | \
               (FT_ULong)(FT_Byte)(_x4)))

typedef struct FT_UnitVector_ {
    FT_F2Dot14 x;
    FT_F2Dot14 y;
} FT_UnitVector;

typedef struct FT_Matrix_ {
    FT_Fixed xx, xy;
    FT_Fixed yx, yy;
} FT_Matrix;

typedef void (*FT_Generic_Finalizer)(void *object);

typedef struct FT_Generic_ {
    void *data;
    FT_Generic_Finalizer finalizer;
} FT_Generic;

FT_END_HEADER

#endif /* FTTYPES_H_ */
