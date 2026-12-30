#ifndef _MIND_OPENSSL_CRYPTO_H
#define _MIND_OPENSSL_CRYPTO_H

#include <stddef.h>
#include <stdint.h>
#include <openssl/opensslv.h>

#ifdef __cplusplus
extern "C" {
#endif

#define OPENSSL_VERSION     0
#define OPENSSL_CFLAGS      1
#define OPENSSL_BUILT_ON    2
#define OPENSSL_PLATFORM    3
#define OPENSSL_DIR         4

typedef struct ossl_lib_ctx_st OSSL_LIB_CTX;
typedef struct ossl_param_st OSSL_PARAM;

unsigned long OpenSSL_version_num(void);
const char *OpenSSL_version(int type);
int OPENSSL_init_crypto(uint64_t opts, const void *settings);

void *CRYPTO_malloc(size_t num, const char *file, int line);
void *CRYPTO_zalloc(size_t num, const char *file, int line);
void CRYPTO_free(void *ptr, const char *file, int line);
void OPENSSL_cleanse(void *ptr, size_t len);
int CRYPTO_memcmp(const void *a, const void *b, size_t len);

#define OPENSSL_malloc(num) CRYPTO_malloc((num), __FILE__, __LINE__)
#define OPENSSL_zalloc(num) CRYPTO_zalloc((num), __FILE__, __LINE__)
#define OPENSSL_free(addr)  CRYPTO_free((addr), __FILE__, __LINE__)

#ifdef __cplusplus
}
#endif

#endif
