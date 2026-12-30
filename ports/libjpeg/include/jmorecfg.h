#ifndef JMORECFG_H
#define JMORECFG_H

/* First-party IJG libjpeg 8.0 type definitions for MIND Core ports (`ports/libjpeg/`, 650-DEV-0010). */

#include <stdint.h>

typedef unsigned char JSAMPLE;
#define GETJSAMPLE(value) ((int)(value))
#define MAXJSAMPLE 255
#define CENTERJSAMPLE 128

typedef short JCOEF;
typedef unsigned char JOCTET;
#define GETJOCTET(value) (value)

typedef uint8_t UINT8;
typedef uint16_t UINT16;
typedef int16_t INT16;
typedef int32_t INT32;
typedef unsigned int JDIMENSION;

#define JPEG_MAX_DIMENSION 65500L

#ifndef HAVE_BOOLEAN
typedef int boolean;
#endif
#ifndef FALSE
#define FALSE 0
#endif
#ifndef TRUE
#define TRUE 1
#endif

#define METHODDEF(type) static type
#define LOCAL(type) static type
#define GLOBAL(type) type
#define EXTERN(type) extern type
#define JMETHOD(type, methodname, arglist) type (*methodname) arglist

#endif /* JMORECFG_H */
