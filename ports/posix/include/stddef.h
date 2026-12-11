#ifndef _MIND_POSIX_STDDEF_H
#define _MIND_POSIX_STDDEF_H

typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ptrdiff_t;

#ifndef __cplusplus
typedef __WCHAR_TYPE__ wchar_t;
#define NULL ((void *)0)
#else
#define NULL nullptr
namespace std {
typedef decltype(nullptr) nullptr_t;
}
using std::nullptr_t;
#endif

typedef struct {
    long long __max_align_ll __attribute__((__aligned__(__alignof__(long long))));
    long double __max_align_ld __attribute__((__aligned__(__alignof__(long double))));
} max_align_t;

#define offsetof(type, member) __builtin_offsetof(type, member)

#endif /* _MIND_POSIX_STDDEF_H */
