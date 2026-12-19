#ifndef _MIND_POSIX_UTIME_H
#define _MIND_POSIX_UTIME_H

#include <sys/time.h>
#include <sys/types.h>

struct utimbuf {
    time_t actime;
    time_t modtime;
};

#ifdef __cplusplus
extern "C" {
#endif

int utime(const char *filename, const struct utimbuf *times);
int utimes(const char *filename, const struct timeval times[2]);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_UTIME_H */
