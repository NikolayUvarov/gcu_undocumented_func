#ifndef _MIND_POSIX_ASSERT_H
#define _MIND_POSIX_ASSERT_H

#ifdef __cplusplus
extern "C" {
#endif

void abort(void) __attribute__((__noreturn__));
int dprintf(int fd, const char *format, ...);

#ifdef __cplusplus
}
#endif

#undef assert
#ifdef NDEBUG
#define assert(expr) ((void)0)
#else
#define assert(expr) \
    ((expr) ? (void)0 : (void)(dprintf(2, "ASSERT FAILED: %s (%s:%d)\n", #expr, __FILE__, __LINE__), abort()))
#endif

#ifndef __cplusplus
#ifndef static_assert
#define static_assert _Static_assert
#endif
#endif

#endif /* _MIND_POSIX_ASSERT_H */
