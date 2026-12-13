#ifndef _MIND_OPENSSL_BIO_H
#define _MIND_OPENSSL_BIO_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct bio_st BIO;
typedef struct bio_method_st BIO_METHOD;

const BIO_METHOD *BIO_s_mem(void);
BIO *BIO_new(const BIO_METHOD *type);
BIO *BIO_new_mem_buf(const void *buf, int len);
int BIO_new_bio_pair(BIO **bio1, size_t writebuf1, BIO **bio2, size_t writebuf2);
int BIO_read(BIO *b, void *data, int dlen);
int BIO_write(BIO *b, const void *data, int dlen);
size_t BIO_ctrl_pending(BIO *b);
#define BIO_pending(b) ((int)BIO_ctrl_pending(b))
int BIO_free(BIO *a);
void BIO_free_all(BIO *a);

#ifdef __cplusplus
}
#endif

#endif
