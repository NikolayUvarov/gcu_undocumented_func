#ifndef _MIND_PORTS_ZCONF_H
#define _MIND_PORTS_ZCONF_H

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#ifndef ZEXTERN
#define ZEXTERN extern
#endif
#ifndef ZEXPORT
#define ZEXPORT
#endif
#ifndef ZEXPORTVA
#define ZEXPORTVA
#endif
#ifndef FAR
#define FAR
#endif
#ifndef OF
#define OF(args) args
#endif
#ifndef Z_ARG
#define Z_ARG(args) args
#endif

#define z_const const

typedef unsigned char  Byte;
typedef Byte           Bytef;
typedef char           charf;
typedef int            intf;
typedef unsigned int   uInt;
typedef uInt           uIntf;
typedef unsigned long  uLong;
typedef uLong          uLongf;
typedef size_t         z_size_t;

typedef void const    *voidpc;
typedef void          *voidpf;
typedef void          *voidp;
typedef uint32_t       z_crc_t;

typedef off_t          z_off_t;
typedef int64_t        z_off64_t;

#define MAX_MEM_LEVEL 9
#define MAX_WBITS     15

#endif /* _MIND_PORTS_ZCONF_H */
