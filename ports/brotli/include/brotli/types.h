#ifndef _MIND_PORTS_BROTLI_TYPES_H
#define _MIND_PORTS_BROTLI_TYPES_H

#include <stddef.h>
#include <stdint.h>

#define BROTLI_BOOL int
#define BROTLI_TRUE 1
#define BROTLI_FALSE 0

typedef void *(*brotli_alloc_func)(void *ctx, size_t len);
typedef void (*brotli_free_func)(void *ctx, void *ptr);

#endif
