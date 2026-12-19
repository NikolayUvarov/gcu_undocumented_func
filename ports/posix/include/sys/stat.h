#ifndef _MIND_POSIX_SYS_STAT_H
#define _MIND_POSIX_SYS_STAT_H

#include <stdint.h>
#include <sys/types.h>
#include <time.h>

#define S_IFMT   0170000U
#define S_IFSOCK 0140000U
#define S_IFLNK  0120000U
#define S_IFREG  0100000U
#define S_IFBLK  0060000U
#define S_IFDIR  0040000U
#define S_IFCHR  0020000U
#define S_IFIFO  0010000U

#define S_ISREG(m)  (((m) & S_IFMT) == S_IFREG)
#define S_ISDIR(m)  (((m) & S_IFMT) == S_IFDIR)
#define S_ISCHR(m)  (((m) & S_IFMT) == S_IFCHR)
#define S_ISBLK(m)  (((m) & S_IFMT) == S_IFBLK)
#define S_ISFIFO(m) (((m) & S_IFMT) == S_IFIFO)
#define S_ISLNK(m)  (((m) & S_IFMT) == S_IFLNK)
#define S_ISSOCK(m) (((m) & S_IFMT) == S_IFSOCK)

#define S_IRWXU 0700U
#define S_IRUSR 0400U
#define S_IWUSR 0200U
#define S_IXUSR 0100U
#define S_IRWXG 0070U
#define S_IRGRP 0040U
#define S_IWGRP 0020U
#define S_IXGRP 0010U
#define S_IRWXO 0007U
#define S_IROTH 0004U
#define S_IWOTH 0002U
#define S_IXOTH 0001U

/* Matches ports/posix/src/fd.rs Stat layout across x86_64 and aarch64. */
struct stat {
    uint64_t st_dev;
    uint64_t st_ino;
    uint32_t st_mode;
    uint32_t st_nlink;
    uint32_t st_uid;
    uint32_t st_gid;
    uint64_t st_rdev;
    int64_t  st_size;
    int64_t  st_blksize;
    int64_t  st_blocks;
    int64_t  st_mtime;
    int64_t  st_atime;
    int64_t  st_ctime;
};

#ifdef __cplusplus
extern "C" {
#endif

int stat(const char *pathname, struct stat *statbuf);
int lstat(const char *pathname, struct stat *statbuf);
int fstat(int fd, struct stat *statbuf);
int fstatat(int dirfd, const char *pathname, struct stat *statbuf, int flags);
int mkdir(const char *pathname, mode_t mode);
mode_t umask(mode_t mask);
int chmod(const char *pathname, mode_t mode);
int fchmod(int fd, mode_t mode);
int utimensat(int dirfd, const char *pathname, const struct timespec times[2], int flags);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SYS_STAT_H */
