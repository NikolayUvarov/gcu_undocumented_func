#ifndef _MIND_PORTS_BROTLI_DECODE_H
#define _MIND_PORTS_BROTLI_DECODE_H

#include <brotli/port.h>
#include <brotli/types.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct MindBrotliDecoder BrotliDecoderState;

typedef enum {
    BROTLI_DECODER_RESULT_ERROR = 0,
    BROTLI_DECODER_RESULT_SUCCESS = 1,
    BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT = 2,
    BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT = 3
} BrotliDecoderResult;

typedef enum {
    BROTLI_DECODER_NO_ERROR = 0,
    BROTLI_DECODER_SUCCESS = 1,
    BROTLI_DECODER_NEEDS_MORE_INPUT = 2,
    BROTLI_DECODER_NEEDS_MORE_OUTPUT = 3,
    BROTLI_DECODER_ERROR_FORMAT_RESERVED = -2,
    BROTLI_DECODER_ERROR_FORMAT_CONTEXT_MAP_REPEAT = -6,
    BROTLI_DECODER_ERROR_FORMAT_BLOCK_LENGTH_1 = -7,
    BROTLI_DECODER_ERROR_FORMAT_DICTIONARY = -9,
    BROTLI_DECODER_ERROR_FORMAT_TRANSFORM = -10,
    BROTLI_DECODER_ERROR_FORMAT_PADDING_1 = -11,
    BROTLI_DECODER_ERROR_FORMAT_PADDING_2 = -12,
    BROTLI_DECODER_ERROR_FORMAT_DISTANCE = -13,
    BROTLI_DECODER_ERROR_DICTIONARY_NOT_SET = -19,
    BROTLI_DECODER_ERROR_INVALID_ARGUMENTS = -20,
    BROTLI_DECODER_ERROR_ALLOC_CONTEXT_MODES = -21
} BrotliDecoderErrorCode;

typedef enum {
    BROTLI_DECODER_PARAM_DISABLE_RING_BUFFER_REALLOCATION = 0,
    BROTLI_DECODER_PARAM_LARGE_WINDOW = 1
} BrotliDecoderParameter;

BrotliDecoderState *BrotliDecoderCreateInstance(
    brotli_alloc_func alloc_cb,
    brotli_free_func free_cb,
    void *cb_ctx);

void BrotliDecoderDestroyInstance(BrotliDecoderState *st);

BROTLI_BOOL BrotliDecoderSetParameter(
    BrotliDecoderState *st,
    BrotliDecoderParameter key,
    uint32_t val);

BrotliDecoderResult BrotliDecoderDecompress(
    size_t src_len,
    const uint8_t *src_buf,
    size_t *dst_len_inout,
    uint8_t *dst_buf);

BrotliDecoderResult BrotliDecoderDecompressStream(
    BrotliDecoderState *st,
    size_t *avail_in,
    const uint8_t **next_in,
    size_t *avail_out,
    uint8_t **next_out,
    size_t *total_out);

BROTLI_BOOL BrotliDecoderHasMoreOutput(const BrotliDecoderState *st);
const uint8_t *BrotliDecoderTakeOutput(BrotliDecoderState *st, size_t *out_len);
BROTLI_BOOL BrotliDecoderIsUsed(const BrotliDecoderState *st);
BROTLI_BOOL BrotliDecoderIsFinished(const BrotliDecoderState *st);
BrotliDecoderErrorCode BrotliDecoderGetErrorCode(const BrotliDecoderState *st);
const char *BrotliDecoderErrorString(BrotliDecoderErrorCode err);
uint32_t BrotliDecoderVersion(void);

BROTLI_BOOL BrotliDecoderAttachDictionary(
    BrotliDecoderState *st,
    int dict_kind,
    size_t dict_len,
    const uint8_t *dict_bytes);

#ifdef __cplusplus
}
#endif

#endif
