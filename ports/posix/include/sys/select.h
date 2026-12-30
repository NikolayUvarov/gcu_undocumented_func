#ifndef _MIND_POSIX_SYS_SELECT_H
#define _MIND_POSIX_SYS_SELECT_H

#include <stdint.h>
#include <string.h>
#include <sys/time.h>
#include <sys/types.h>

#define FD_SETSIZE 256

typedef struct {
    uint64_t bits[4];
} fd_set;

#define FD_ZERO(set)       memset((set), 0, sizeof(fd_set))
#define FD_SET(fd, set)    ((void)(((unsigned)(fd) < FD_SETSIZE) ? ((set)->bits[(unsigned)(fd) >> 6] |= (1ULL << ((unsigned)(fd) & 63U))) : 0ULL))
#define FD_CLR(fd, set)    ((void)(((unsigned)(fd) < FD_SETSIZE) ? ((set)->bits[(unsigned)(fd) >> 6] &= ~(1ULL << ((unsigned)(fd) & 63U))) : 0ULL))
#define FD_ISSET(fd, set)  (((unsigned)(fd) < FD_SETSIZE) && (((set)->bits[(unsigned)(fd) >> 6] & (1ULL << ((unsigned)(fd) & 63U))) != 0ULL))

#ifdef __cplusplus
extern "C" {
#endif

int select(int nfds, fd_set *readfds, fd_set *writefds, fd_set *exceptfds, struct timeval *timeout);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SYS_SELECT_H */
