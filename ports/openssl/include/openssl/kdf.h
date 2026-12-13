#ifndef _MIND_OPENSSL_KDF_H
#define _MIND_OPENSSL_KDF_H

#include <openssl/evp.h>

#ifdef __cplusplus
extern "C" {
#endif

int EVP_PKEY_CTX_set_hkdf_md(EVP_PKEY_CTX *ctx, const EVP_MD *md);
int EVP_PKEY_CTX_set1_hkdf_salt(EVP_PKEY_CTX *ctx, const unsigned char *salt, int saltlen);
int EVP_PKEY_CTX_set1_hkdf_key(EVP_PKEY_CTX *ctx, const unsigned char *key, int keylen);
int EVP_PKEY_CTX_add1_hkdf_info(EVP_PKEY_CTX *ctx, const unsigned char *info, int infolen);

#ifdef __cplusplus
}
#endif

#endif
