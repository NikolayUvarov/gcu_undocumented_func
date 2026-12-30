#ifndef _MIND_POSIX_SYS_TYPES_H
#define _MIND_POSIX_SYS_TYPES_H

#include <stddef.h>
#include <stdint.h>

typedef long ssize_t;
typedef int64_t off_t;
typedef int32_t pid_t;
typedef uint32_t uid_t;
typedef uint32_t gid_t;
typedef uint32_t mode_t;
typedef uint32_t nlink_t;
typedef uint64_t dev_t;
typedef uint64_t ino_t;
typedef int64_t blksize_t;
typedef int64_t blkcnt_t;
typedef int64_t time_t;
typedef int64_t suseconds_t;
typedef uint32_t useconds_t;
typedef int clockid_t;
typedef uint32_t socklen_t;

typedef unsigned long pthread_t;
typedef uint32_t pthread_key_t;
typedef int pthread_once_t;

#endif /* _MIND_POSIX_SYS_TYPES_H */
