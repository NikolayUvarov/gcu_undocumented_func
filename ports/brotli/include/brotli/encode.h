#ifndef _MIND_PORTS_BROTLI_ENCODE_H
#define _MIND_PORTS_BROTLI_ENCODE_H

#include <brotli/port.h>
#include <brotli/types.h>

#ifdef __cplusplus
extern "C" {
#endif

#define BROTLI_MIN_WINDOW_BITS 10
#define BROTLI_MAX_WINDOW_BITS 24
#define BROTLI_DEFAULT_WINDOW 22
#define BROTLI_MIN_QUALITY 0
#define BROTLI_MAX_QUALITY 11
#define BROTLI_DEFAULT_QUALITY 6

typedef struct MindBrotliEncoder BrotliEncoderState;

typedef enum {
    BROTLI_MODE_GENERIC = 0,
    BROTLI_MODE_TEXT = 1,
    BROTLI_MODE_FONT = 2
} BrotliEncoderMode;

#define BROTLI_DEFAULT_MODE BROTLI_MODE_GENERIC

typedef enum {
    BROTLI_OPERATION_PROCESS = 0,
    BROTLI_OPERATION_FLUSH = 1,
    BROTLI_OPERATION_FINISH = 2,
    BROTLI_OPERATION_EMIT_METADATA = 3
} BrotliEncoderOperation;

typedef enum {
    BROTLI_PARAM_MODE = 0,
    BROTLI_PARAM_QUALITY = 1,
    BROTLI_PARAM_LGWIN = 2,
    BROTLI_PARAM_LGBLOCK = 3,
    BROTLI_PARAM_SIZE_HINT = 5
} BrotliEncoderParameter;

BrotliEncoderState *BrotliEncoderCreateInstance(
    brotli_alloc_func alloc_cb,
    brotli_free_func free_cb,
    void *cb_ctx);

void BrotliEncoderDestroyInstance(BrotliEncoderState *st);

BROTLI_BOOL BrotliEncoderSetParameter(
    BrotliEncoderState *st,
    BrotliEncoderParameter key,
    uint32_t val);

size_t BrotliEncoderMaxCompressedSize(size_t input_len);

BROTLI_BOOL BrotliEncoderCompress(
    int quality,
    int lgwin,
    BrotliEncoderMode mode,
    size_t src_len,
    const uint8_t *src_buf,
    size_t *dst_len_inout,
    uint8_t *dst_buf);

BROTLI_BOOL BrotliEncoderCompressStream(
    BrotliEncoderState *st,
    BrotliEncoderOperation op,
    size_t *avail_in,
    const uint8_t **next_in,
    size_t *avail_out,
    uint8_t **next_out,
    size_t *total_out);

BROTLI_BOOL BrotliEncoderIsFinished(BrotliEncoderState *st);
BROTLI_BOOL BrotliEncoderHasMoreOutput(BrotliEncoderState *st);
const uint8_t *BrotliEncoderTakeOutput(BrotliEncoderState *st, size_t *out_len);
uint32_t BrotliEncoderVersion(void);

#ifdef __cplusplus
}
#endif

#endif
