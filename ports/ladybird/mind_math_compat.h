/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once

#include <errno.h>
#include <math.h>
#include <netinet/in.h>
#include <signal.h>
#include <sqlite3.h>
#include <sys/socket.h>
#include <sys/types.h>
#include "mind_harfbuzz_compat.h"

#ifdef __cplusplus
#    include <algorithm>
#    include <cmath>
#    include <initializer_list>
#    include <memory>
#    include <new>
#    include <string>
#    include <utility>
#    include <vector>

[[nodiscard]] void* operator new(std::size_t size, std::nothrow_t const&) noexcept;
[[nodiscard]] void* operator new[](std::size_t size, std::nothrow_t const&) noexcept;
[[nodiscard]] void* operator new(std::size_t size, std::align_val_t alignment, std::nothrow_t const&) noexcept;
[[nodiscard]] void* operator new[](std::size_t size, std::align_val_t alignment, std::nothrow_t const&) noexcept;
void operator delete(void* ptr, std::nothrow_t const&) noexcept;
void operator delete[](void* ptr, std::nothrow_t const&) noexcept;
void operator delete(void* ptr, std::align_val_t alignment, std::nothrow_t const&) noexcept;
void operator delete[](void* ptr, std::align_val_t alignment, std::nothrow_t const&) noexcept;
#endif

#ifndef SQLITE_UTF8
#    define SQLITE_UTF8 1
#endif
#ifndef SQLITE_STMTSTATUS_REPREPARE
#    define SQLITE_STMTSTATUS_REPREPARE 5
#endif

static inline void sqlite3_interrupt(sqlite3*) { }
static inline int sqlite3_stmt_status(sqlite3_stmt*, int, int) { return 0; }
static inline int sqlite3_bind_blob64(sqlite3_stmt* stmt, int idx, void const* val, sqlite3_uint64 n, sqlite3_destructor_type dtor)
{
    return n > 0x7fffffffULL ? SQLITE_TOOBIG : sqlite3_bind_blob(stmt, idx, val, (int)n, dtor);
}
static inline int sqlite3_bind_text64(sqlite3_stmt* stmt, int idx, char const* val, sqlite3_uint64 n, sqlite3_destructor_type dtor, unsigned char)
{
    return n > 0x7fffffffULL ? SQLITE_TOOBIG : sqlite3_bind_text(stmt, idx, val, (int)n, dtor);
}

#ifndef EPROTO
#    define EPROTO 71
#endif

#ifndef MSG_CTRUNC
#    define MSG_CTRUNC 0x08
#endif

#ifndef SCM_RIGHTS
#    define SCM_RIGHTS 0x01
struct cmsghdr {
    size_t cmsg_len;
    int cmsg_level;
    int cmsg_type;
};
#    define CMSG_ALIGN(len) (((len) + sizeof(size_t) - 1) & ~(sizeof(size_t) - 1))
#    define CMSG_DATA(cmsg) ((unsigned char*)((struct cmsghdr*)(cmsg) + 1))
#    define CMSG_SPACE(len) (CMSG_ALIGN(sizeof(struct cmsghdr)) + CMSG_ALIGN(len))
#    define CMSG_LEN(len) (CMSG_ALIGN(sizeof(struct cmsghdr)) + (len))
#    define CMSG_FIRSTHDR(mhdr) ((size_t)(mhdr)->msg_controllen >= sizeof(struct cmsghdr) ? (struct cmsghdr*)(mhdr)->msg_control : (struct cmsghdr*)0)
#    define CMSG_NXTHDR(mhdr, cmsg) \
        (((cmsg) == 0 || (cmsg)->cmsg_len < sizeof(struct cmsghdr) || \
          (size_t)((unsigned char*)(cmsg) - (unsigned char*)(mhdr)->msg_control) + CMSG_ALIGN((cmsg)->cmsg_len) + sizeof(struct cmsghdr) > (size_t)(mhdr)->msg_controllen) \
             ? (struct cmsghdr*)0 \
             : (struct cmsghdr*)((unsigned char*)(cmsg) + CMSG_ALIGN((cmsg)->cmsg_len)))
#endif

#ifndef SO_PEERCRED
#    define SO_PEERCRED 17
struct ucred {
    pid_t pid;
    uid_t uid;
    gid_t gid;
};
#endif

#ifndef ETXTBSY
#    define ETXTBSY 26
#endif
#ifndef EMLINK
#    define EMLINK 31
#endif
#ifndef ENOLCK
#    define ENOLCK 37
#endif
#ifndef ENOMSG
#    define ENOMSG 42
#endif
#ifndef EIDRM
#    define EIDRM 43
#endif
#ifndef EDESTADDRREQ
#    define EDESTADDRREQ 89
#endif
#ifndef EPROTOTYPE
#    define EPROTOTYPE 91
#endif
#ifndef ESOCKTNOSUPPORT
#    define ESOCKTNOSUPPORT 94
#endif
#ifndef EPFNOSUPPORT
#    define EPFNOSUPPORT 96
#endif
#ifndef ENETDOWN
#    define ENETDOWN 100
#endif
#ifndef ENETRESET
#    define ENETRESET 102
#endif
#ifndef ESHUTDOWN
#    define ESHUTDOWN 108
#endif
#ifndef EHOSTDOWN
#    define EHOSTDOWN 112
#endif
#ifndef EHOSTUNREACH
#    define EHOSTUNREACH 113
#endif
#ifndef EALREADY
#    define EALREADY 114
#endif
#ifndef ESTALE
#    define ESTALE 116
#endif
#ifndef ECANCELED
#    define ECANCELED 125
#endif

#ifndef SIGTSTP
#    define SIGTSTP 20
#endif
#ifndef SIGTTIN
#    define SIGTTIN 21
#endif
#ifndef SIGTTOU
#    define SIGTTOU 22
#endif

#ifndef INET6_ADDRSTRLEN
#    define INET6_ADDRSTRLEN 46
struct in6_addr {
    uint8_t s6_addr[16];
};
struct sockaddr_in6 {
    sa_family_t sin6_family;
    in_port_t sin6_port;
    uint32_t sin6_flowinfo;
    struct in6_addr sin6_addr;
    uint32_t sin6_scope_id;
};
#endif

#ifdef __cplusplus
extern "C" {
#endif

int shm_open(char const* name, int oflag, mode_t mode);
int shm_unlink(char const* name);
int pthread_sigmask(int how, sigset_t const* set, sigset_t* oldset);

long lround(double x);
long lroundf(float x);
long long llround(double x);
long long llroundf(float x);
long lrint(double x);
long lrintf(float x);
long long llrint(double x);
long long llrintf(float x);
double modf(double x, double* iptr);
float modff(float x, float* iptr);
double fdim(double x, double y);
float fdimf(float x, float y);
double remainder(double x, double y);
float remainderf(float x, float y);
double nextafter(double x, double y);
float nextafterf(float x, float y);
double nan(char const* tagp);
float nanf(char const* tagp);
double log10(double x);

#ifdef __cplusplus
}

namespace std {
using ::fdim;
using ::fdimf;
using ::llrint;
using ::llrintf;
using ::llround;
using ::llroundf;
using ::log10;
using ::lrint;
using ::lrintf;
using ::lround;
using ::lroundf;
using ::modf;
using ::modff;
using ::nan;
using ::nanf;
using ::nextafter;
using ::nextafterf;
using ::remainder;
using ::remainderf;
} // namespace std
#endif
