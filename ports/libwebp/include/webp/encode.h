#ifndef WEBP_WEBP_ENCODE_H_
#define WEBP_WEBP_ENCODE_H_

/* First-party libwebp 1.4.0 encoder C ABI header for MIND Core ports (`ports/libwebp/`, 650-DEV-0010). */

#include "./types.h"

#ifdef __cplusplus
extern "C" {
#endif

#define WEBP_ENCODER_ABI_VERSION 0x020f
#define WEBP_MAX_DIMENSION 16383

WEBP_EXTERN int WebPGetEncoderVersion(void);

WEBP_EXTERN size_t WebPEncodeRGB(
    const uint8_t *rgb,
    int width,
    int height,
    int stride,
    float quality_factor,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeBGR(
    const uint8_t *bgr,
    int width,
    int height,
    int stride,
    float quality_factor,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeRGBA(
    const uint8_t *rgba,
    int width,
    int height,
    int stride,
    float quality_factor,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeBGRA(
    const uint8_t *bgra,
    int width,
    int height,
    int stride,
    float quality_factor,
    uint8_t **output);

WEBP_EXTERN size_t WebPEncodeLosslessRGB(
    const uint8_t *rgb,
    int width,
    int height,
    int stride,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeLosslessBGR(
    const uint8_t *bgr,
    int width,
    int height,
    int stride,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeLosslessRGBA(
    const uint8_t *rgba,
    int width,
    int height,
    int stride,
    uint8_t **output);
WEBP_EXTERN size_t WebPEncodeLosslessBGRA(
    const uint8_t *bgra,
    int width,
    int height,
    int stride,
    uint8_t **output);

#ifdef __cplusplus
}
#endif

#endif /* WEBP_WEBP_ENCODE_H_ */
