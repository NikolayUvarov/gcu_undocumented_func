#ifndef _MIND_POSIX_SYS_RESOURCE_H
#define _MIND_POSIX_SYS_RESOURCE_H

#include <stdint.h>

typedef uint64_t rlim_t;

#define RLIM_INFINITY (~(rlim_t)0)

#define RLIMIT_STACK  3
#define RLIMIT_CORE   4
#define RLIMIT_NOFILE 7
#define RLIMIT_AS     9

struct rlimit {
    rlim_t rlim_cur;
    rlim_t rlim_max;
};

#ifdef __cplusplus
extern "C" {
#endif

int getrlimit(int resource, struct rlimit *rlim);
int setrlimit(int resource, const struct rlimit *rlim);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SYS_RESOURCE_H */
