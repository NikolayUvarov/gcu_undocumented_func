#ifndef WEBP_WEBP_DECODE_H_
#define WEBP_WEBP_DECODE_H_

/* First-party libwebp 1.4.0 decoder C ABI header for MIND Core ports (`ports/libwebp/`, 650-DEV-0010). */

#include "./types.h"

#ifdef __cplusplus
extern "C" {
#endif

#define WEBP_DECODER_ABI_VERSION 0x0209

WEBP_EXTERN int WebPGetDecoderVersion(void);

WEBP_EXTERN int WebPGetInfo(const uint8_t *data, size_t data_size, int *width, int *height);

WEBP_EXTERN uint8_t *WebPDecodeRGBA(const uint8_t *data, size_t data_size, int *width, int *height);
WEBP_EXTERN uint8_t *WebPDecodeARGB(const uint8_t *data, size_t data_size, int *width, int *height);
WEBP_EXTERN uint8_t *WebPDecodeBGRA(const uint8_t *data, size_t data_size, int *width, int *height);
WEBP_EXTERN uint8_t *WebPDecodeRGB(const uint8_t *data, size_t data_size, int *width, int *height);
WEBP_EXTERN uint8_t *WebPDecodeBGR(const uint8_t *data, size_t data_size, int *width, int *height);

WEBP_EXTERN uint8_t *WebPDecodeRGBAInto(
    const uint8_t *data,
    size_t data_size,
    uint8_t *output_buffer,
    size_t output_buffer_size,
    int output_stride);
WEBP_EXTERN uint8_t *WebPDecodeARGBInto(
    const uint8_t *data,
    size_t data_size,
    uint8_t *output_buffer,
    size_t output_buffer_size,
    int output_stride);
WEBP_EXTERN uint8_t *WebPDecodeBGRAInto(
    const uint8_t *data,
    size_t data_size,
    uint8_t *output_buffer,
    size_t output_buffer_size,
    int output_stride);
WEBP_EXTERN uint8_t *WebPDecodeRGBInto(
    const uint8_t *data,
    size_t data_size,
    uint8_t *output_buffer,
    size_t output_buffer_size,
    int output_stride);
WEBP_EXTERN uint8_t *WebPDecodeBGRInto(
    const uint8_t *data,
    size_t data_size,
    uint8_t *output_buffer,
    size_t output_buffer_size,
    int output_stride);

typedef enum VP8StatusCode {
    VP8_STATUS_OK = 0,
    VP8_STATUS_OUT_OF_MEMORY,
    VP8_STATUS_INVALID_PARAM,
    VP8_STATUS_BITSTREAM_ERROR,
    VP8_STATUS_UNSUPPORTED_FEATURE,
    VP8_STATUS_SUSPENDED,
    VP8_STATUS_USER_ABORT,
    VP8_STATUS_NOT_ENOUGH_DATA
} VP8StatusCode;

typedef struct WebPBitstreamFeatures {
    int width;
    int height;
    int has_alpha;
    int has_animation;
    int format; /* 0 = undefined/mixed, 1 = lossy (VP8), 2 = lossless (VP8L) */
    uint32_t pad[5];
} WebPBitstreamFeatures;

WEBP_EXTERN VP8StatusCode WebPGetFeaturesInternal(
    const uint8_t *data,
    size_t data_size,
    WebPBitstreamFeatures *features,
    int version);

static WEBP_INLINE VP8StatusCode WebPGetFeatures(
    const uint8_t *data,
    size_t data_size,
    WebPBitstreamFeatures *features) {
    return WebPGetFeaturesInternal(data, data_size, features, WEBP_DECODER_ABI_VERSION);
}

#ifdef __cplusplus
}
#endif

#endif /* WEBP_WEBP_DECODE_H_ */
