#ifndef _MIND_POSIX_DIRENT_H
#define _MIND_POSIX_DIRENT_H

#include <stdint.h>
#include <sys/types.h>

#define DT_UNKNOWN 0
#define DT_FIFO    1
#define DT_CHR     2
#define DT_DIR     4
#define DT_BLK     6
#define DT_REG     8
#define DT_LNK     10
#define DT_SOCK    12
#define DT_WHT     14

struct dirent {
    uint64_t d_ino;
    uint8_t d_type;
    char d_name[256];
};

typedef struct _MIND_DirStream DIR;

#ifdef __cplusplus
extern "C" {
#endif

DIR *opendir(const char *name);
DIR *fdopendir(int fd);
struct dirent *readdir(DIR *dirp);
void rewinddir(DIR *dirp);
int closedir(DIR *dirp);
int dirfd(DIR *dirp);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_DIRENT_H */
