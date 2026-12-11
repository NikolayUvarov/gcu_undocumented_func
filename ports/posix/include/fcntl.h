#ifndef _MIND_POSIX_FCNTL_H
#define _MIND_POSIX_FCNTL_H

#include <sys/types.h>

#define O_RDONLY    0x00000
#define O_WRONLY    0x00001
#define O_RDWR      0x00002
#define O_ACCMODE   0x00003
#define O_CREAT     0x00040
#define O_EXCL      0x00080
#define O_TRUNC     0x00200
#define O_APPEND    0x00400
#define O_NONBLOCK  0x00800
#define O_DIRECTORY 0x10000
#define O_CLOEXEC   0x80000

#define AT_FDCWD     (-100)
#define AT_REMOVEDIR 0x200

#define F_DUPFD         0
#define F_GETFD         1
#define F_SETFD         2
#define F_GETFL         3
#define F_SETFL         4
#define F_DUPFD_CLOEXEC 1030

#define FD_CLOEXEC 1

#ifdef __cplusplus
extern "C" {
#endif

/* Direct 3-argument / 4-argument ABI matching ports/posix/src/fd.rs; wrappers allow 2-arg C calls seamlessly. */
int __mind_open3(const char *pathname, int flags, mode_t mode) __asm__("open");
int __mind_openat4(int dirfd, const char *pathname, int flags, mode_t mode) __asm__("openat");
int __mind_fcntl3(int fd, int cmd, unsigned long arg) __asm__("fcntl");

int creat(const char *pathname, mode_t mode);

#ifndef __cplusplus
static inline int __mind_open_dispatch(const char *p, int f, mode_t m) { return __mind_open3(p, f, m); }
#define __MIND_OPEN_PICK(_1, _2, _3, NAME, ...) NAME
#define open(...) __MIND_OPEN_PICK(__VA_ARGS__, __mind_open_dispatch, __mind_open2_helper)(__VA_ARGS__)
static inline int __mind_open2_helper(const char *p, int f) { return __mind_open3(p, f, 0644); }

static inline int __mind_openat_dispatch(int d, const char *p, int f, mode_t m) { return __mind_openat4(d, p, f, m); }
#define __MIND_OPENAT_PICK(_1, _2, _3, _4, NAME, ...) NAME
#define openat(...) __MIND_OPENAT_PICK(__VA_ARGS__, __mind_openat_dispatch, __mind_openat3_helper)(__VA_ARGS__)
static inline int __mind_openat3_helper(int d, const char *p, int f) { return __mind_openat4(d, p, f, 0644); }

#define __MIND_FCNTL_PICK(_1, _2, _3, NAME, ...) NAME
#define fcntl(...) __MIND_FCNTL_PICK(__VA_ARGS__, __mind_fcntl3_helper, __mind_fcntl2_helper)(__VA_ARGS__)
static inline int __mind_fcntl3_helper(int fd, int cmd, unsigned long arg) { return __mind_fcntl3(fd, cmd, arg); }
static inline int __mind_fcntl2_helper(int fd, int cmd) { return __mind_fcntl3(fd, cmd, 0UL); }
#endif

#ifdef __cplusplus
}

inline int open(const char *pathname, int flags, mode_t mode = 0644) {
    return __mind_open3(pathname, flags, mode);
}

inline int openat(int dirfd, const char *pathname, int flags, mode_t mode = 0644) {
    return __mind_openat4(dirfd, pathname, flags, mode);
}

inline int fcntl(int fd, int cmd, unsigned long arg = 0UL) {
    return __mind_fcntl3(fd, cmd, arg);
}
#endif

#endif /* _MIND_POSIX_FCNTL_H */
