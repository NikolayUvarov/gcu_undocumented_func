#ifndef WEBP_WEBP_TYPES_H_
#define WEBP_WEBP_TYPES_H_

/* First-party libwebp 1.4.0 common types header for MIND Core ports (`ports/libwebp/`, 650-DEV-0010). */

#include <inttypes.h>
#include <stddef.h>
#include <stdint.h>

#ifndef WEBP_INLINE
#ifdef __cplusplus
#define WEBP_INLINE inline
#else
#define WEBP_INLINE __inline__
#endif
#endif

#ifndef WEBP_EXTERN
#define WEBP_EXTERN extern
#endif

#define WEBP_ABI_IS_INCOMPATIBLE(a, b) (((a) >> 8) != ((b) >> 8))

#ifdef __cplusplus
extern "C" {
#endif

#ifndef WEBP_FREE_DECLARED
#define WEBP_FREE_DECLARED 1
WEBP_EXTERN void WebPFree(void *ptr);
#endif

#ifdef __cplusplus
}
#endif

#endif /* WEBP_WEBP_TYPES_H_ */
