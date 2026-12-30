#ifndef _MIND_POSIX_SETJMP_H
#define _MIND_POSIX_SETJMP_H

#include <stdint.h>

typedef uint64_t jmp_buf[24];
typedef uint64_t sigjmp_buf[24];

#ifdef __cplusplus
extern "C" {
#endif

int setjmp(jmp_buf env) __attribute__((__returns_twice__));
void longjmp(jmp_buf env, int val) __attribute__((__noreturn__));

int _setjmp(jmp_buf env) __attribute__((__returns_twice__));
void _longjmp(jmp_buf env, int val) __attribute__((__noreturn__));

int sigsetjmp(sigjmp_buf env, int savesigs) __attribute__((__returns_twice__));
void siglongjmp(sigjmp_buf env, int val) __attribute__((__noreturn__));

#ifdef __cplusplus
}
#endif

#endif /* _MIND_POSIX_SETJMP_H */
