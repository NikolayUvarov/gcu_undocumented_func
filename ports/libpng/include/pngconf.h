#ifndef _MIND_PORTS_PNGCONF_H
#define _MIND_PORTS_PNGCONF_H

/* First-party `<pngconf.h>` for MIND Core ports (`ports/libpng/`, 650-DEV-0009). */

#include <limits.h>
#include <setjmp.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

#define PNG_CONST const
#define PNGCAPI
#define PNGAPI
#define PNGCBAPI
#define PNG_EXPORT(ordinal, type, name, args) extern type name args
#define PNG_CALLBACK(type, name, args) type (*name) args

typedef uint8_t png_byte;
typedef int16_t png_int_16;
typedef uint16_t png_uint_16;
typedef int32_t png_int_32;
typedef uint32_t png_uint_32;
typedef size_t png_size_t;
typedef size_t png_alloc_size_t;
typedef ptrdiff_t png_ptrdiff_t;
typedef int32_t png_fixed_point;

typedef void *png_voidp;
typedef const void *png_const_voidp;
typedef png_byte *png_bytep;
typedef const png_byte *png_const_bytep;
typedef png_byte **png_bytepp;
typedef png_uint_32 *png_uint_32p;
typedef const png_uint_32 *png_const_uint_32p;
typedef png_int_32 *png_int_32p;
typedef png_uint_16 *png_uint_16p;
typedef const png_uint_16 *png_const_uint_16p;
typedef char *png_charp;
typedef const char *png_const_charp;
typedef char **png_charpp;
typedef FILE *png_FILE_p;

#endif /* _MIND_PORTS_PNGCONF_H */
