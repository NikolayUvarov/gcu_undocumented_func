#ifndef _MIND_POSIX_CXXABI_H
#define _MIND_POSIX_CXXABI_H

#include <stddef.h>

#ifdef __cplusplus
namespace __cxxabiv1 {
extern "C" char *__cxa_demangle(const char *mangled_name, char *output_buffer, size_t *length, int *status);
}
namespace abi = __cxxabiv1;
#endif

#endif /* _MIND_POSIX_CXXABI_H */
