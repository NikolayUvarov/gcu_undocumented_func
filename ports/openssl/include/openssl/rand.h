#ifndef _MIND_OPENSSL_RAND_H
#define _MIND_OPENSSL_RAND_H

#ifdef __cplusplus
extern "C" {
#endif

int RAND_bytes(unsigned char *buf, int num);
int RAND_priv_bytes(unsigned char *buf, int num);
int RAND_status(void);

#ifdef __cplusplus
}
#endif

#endif
