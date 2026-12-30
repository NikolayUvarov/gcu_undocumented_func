#ifndef _MIND_POSIX_SHARED_MATH_H
#define _MIND_POSIX_SHARED_MATH_H

#include <math.h>

#ifndef LIBC_MATH_NO_ERRNO
#define LIBC_MATH_NO_ERRNO 1
#endif
#ifndef LIBC_MATH_NO_EXCEPT
#define LIBC_MATH_NO_EXCEPT 2
#endif
#ifndef LIBC_MATH_ASSUME_ROUND_NEAREST_ONLY
#define LIBC_MATH_ASSUME_ROUND_NEAREST_ONLY 4
#endif
#ifndef LIBC_NAMESPACE
#define LIBC_NAMESPACE __llvm_libc_mind
#endif

#ifdef __cplusplus
namespace LIBC_NAMESPACE::shared {
using ::acos;
using ::acosf;
using ::acosh;
using ::acoshf;
using ::asin;
using ::asinf;
using ::asinh;
using ::asinhf;
using ::atan;
using ::atanf;
using ::atan2;
using ::atan2f;
using ::atanh;
using ::atanhf;
using ::cbrt;
using ::cbrtf;
using ::cos;
using ::cosf;
using ::cosh;
using ::coshf;
using ::exp;
using ::expf;
using ::exp2;
using ::exp2f;
using ::expm1;
using ::expm1f;
using ::hypot;
using ::hypotf;
using ::log;
using ::logf;
using ::log10;
using ::log10f;
using ::log1p;
using ::log1pf;
using ::log2;
using ::log2f;
using ::pow;
using ::powf;
using ::sin;
using ::sinf;
using ::sincos;
using ::sincosf;
using ::sinh;
using ::sinhf;
using ::tan;
using ::tanf;
using ::tanh;
using ::tanhf;
} // namespace LIBC_NAMESPACE::shared
#endif

#endif /* _MIND_POSIX_SHARED_MATH_H */
