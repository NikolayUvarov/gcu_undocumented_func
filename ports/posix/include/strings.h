#ifndef _MIND_POSIX_STRINGS_H
#define _MIND_POSIX_STRINGS_H

#include <stddef.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

int bcmp(const void *s1, const void *s2, size_t n);

static inline void bzero(void *s, size_t n) {
    memset(s, 0, n);
}

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_STRINGS_H */
