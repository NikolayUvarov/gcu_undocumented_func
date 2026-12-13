#ifndef _MIND_OPENSSL_X509_H
#define _MIND_OPENSSL_X509_H

#include <stddef.h>
#include <openssl/evp.h>

#ifdef __cplusplus
extern "C" {
#endif

#define X509_V_OK                                       0
#define X509_V_ERR_CERT_SIGNATURE_FAILURE               7
#define X509_V_ERR_CERT_NOT_YET_VALID                   9
#define X509_V_ERR_CERT_HAS_EXPIRED                     10
#define X509_V_ERR_DEPTH_ZERO_SELF_SIGNED_CERT          18
#define X509_V_ERR_SELF_SIGNED_CERT_IN_CHAIN            19
#define X509_V_ERR_UNABLE_TO_GET_ISSUER_CERT_LOCALLY    20
#define X509_V_ERR_INVALID_CA                           24
#define X509_V_ERR_CERT_UNTRUSTED                       27
#define X509_V_ERR_HOSTNAME_MISMATCH                    62
#define X509_V_ERR_IP_ADDRESS_MISMATCH                  64

typedef struct x509_st X509;
typedef struct X509_name_st X509_NAME;
typedef struct x509_store_st X509_STORE;

void X509_free(X509 *a);
X509 *d2i_X509(X509 **a, const unsigned char **pp, long length);
EVP_PKEY *X509_get_pubkey(X509 *x);
X509_NAME *X509_get_subject_name(const X509 *a);
X509_NAME *X509_get_issuer_name(const X509 *a);
char *X509_NAME_oneline(const X509_NAME *a, char *buf, int size);
int X509_verify(X509 *a, EVP_PKEY *r);

X509_STORE *X509_STORE_new(void);
void X509_STORE_free(X509_STORE *v);
int X509_STORE_add_cert(X509_STORE *ctx, X509 *x);

#ifdef __cplusplus
}
#endif

#endif
