#ifndef _MIND_PORTS_WOFF2_DECODE_H
#define _MIND_PORTS_WOFF2_DECODE_H

#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <woff2/output.h>

#ifdef __cplusplus
extern "C" {
#endif

size_t woff2_compute_final_size(const uint8_t *data, size_t length);

int woff2_convert_to_ttf(
    uint8_t *result,
    size_t result_length,
    const uint8_t *data,
    size_t length);

int woff2_convert_to_ttf_alloc(
    const uint8_t *data,
    size_t length,
    uint8_t **out_buf,
    size_t *out_len);

int woff2_convert_ttf_to_woff2_alloc(
    const uint8_t *ttf_data,
    size_t ttf_length,
    uint8_t **out_buf,
    size_t *out_len);

#ifdef __cplusplus
} // extern "C"

namespace woff2 {

inline size_t ComputeWOFF2FinalSize(const uint8_t *data, size_t length) {
    return woff2_compute_final_size(data, length);
}

inline bool ConvertWOFF2ToTTF(
    uint8_t *result,
    size_t result_length,
    const uint8_t *data,
    size_t length) {
    return woff2_convert_to_ttf(result, result_length, data, length) != 0;
}

inline bool ConvertWOFF2ToTTF(
    const uint8_t *data,
    size_t length,
    WOFF2Out *out) {
    if (!out) {
        return false;
    }
    uint8_t *buf = nullptr;
    size_t out_len = 0;
    if (!woff2_convert_to_ttf_alloc(data, length, &buf, &out_len) || !buf) {
        return false;
    }
    bool ok = out->Write(buf, 0, out_len);
    free(buf);
    return ok;
}

} // namespace woff2
#endif /* __cplusplus */

#endif /* _MIND_PORTS_WOFF2_DECODE_H */
