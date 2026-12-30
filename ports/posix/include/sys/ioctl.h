#ifndef _MIND_POSIX_SYS_IOCTL_H
#define _MIND_POSIX_SYS_IOCTL_H

#define TIOCGWINSZ 0x5413UL
#define TIOCSWINSZ 0x5414UL
#define FIONREAD   0x541BUL
#define FIONBIO    0x5421UL

struct winsize {
    unsigned short ws_row;
    unsigned short ws_col;
    unsigned short ws_xpixel;
    unsigned short ws_ypixel;
};

#ifdef __cplusplus
extern "C" {
#endif

int ioctl(int fd, unsigned long request, ...);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SYS_IOCTL_H */
