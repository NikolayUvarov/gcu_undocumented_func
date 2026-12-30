#ifndef _MIND_POSIX_MALLOC_H
#define _MIND_POSIX_MALLOC_H

#include <stddef.h>
#include <stdlib.h>

#ifdef __cplusplus
extern "C" {
#endif

size_t malloc_usable_size(const void *ptr);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_MALLOC_H */
