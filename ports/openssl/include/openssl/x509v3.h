#ifndef _MIND_OPENSSL_X509V3_H
#define _MIND_OPENSSL_X509V3_H

#include <stddef.h>
#include <openssl/x509.h>

#ifdef __cplusplus
extern "C" {
#endif

int X509_check_host(X509 *x, const char *chk, size_t chklen, unsigned int flags, char **peername);
int X509_check_ip_asc(X509 *x, const char *ipasc, unsigned int flags);

#ifdef __cplusplus
}
#endif

#endif
