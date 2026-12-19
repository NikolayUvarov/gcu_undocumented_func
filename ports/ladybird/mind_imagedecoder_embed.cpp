// SPDX-License-Identifier: BSD-2-Clause

#include "mind_webview_embed.h"

#include <AK/Span.h>
#include <LibGfx/Bitmap.h>
#include <LibGfx/ImageFormats/ImageDecoder.h>
#include <stdlib.h>
#include <string.h>

namespace {

int decode_image_common(
    uint8_t const* encoded_bytes,
    size_t encoded_len,
    bool want_rgba,
    uint8_t** out_pixels_malloc,
    int32_t* out_width,
    int32_t* out_height)
{
    if (!encoded_bytes || encoded_len == 0 || !out_pixels_malloc || !out_width || !out_height)
        return -1;
    *out_pixels_malloc = nullptr;
    *out_width = 0;
    *out_height = 0;

    auto decoder_or_error = Gfx::ImageDecoder::try_create_for_raw_bytes(ReadonlyBytes { encoded_bytes, encoded_len });
    if (decoder_or_error.is_error() || !decoder_or_error.value())
        return -2;
    auto decoder = decoder_or_error.release_value();
    auto frame_or_error = decoder->frame(0);
    if (frame_or_error.is_error())
        return -3;

    auto const& bmp = *frame_or_error.value().image;
    int32_t const w = bmp.width();
    int32_t const h = bmp.height();
    if (w <= 0 || h <= 0 || static_cast<uint64_t>(w) * static_cast<uint64_t>(h) > (64ull * 1024ull * 1024ull))
        return -4;

    size_t const byte_len = static_cast<size_t>(w) * static_cast<size_t>(h) * 4uz;
    auto* buf = static_cast<uint8_t*>(malloc(byte_len));
    if (!buf)
        return -5;

    for (int32_t y = 0; y < h; ++y) {
        uint8_t* dst_row = buf + static_cast<size_t>(y) * static_cast<size_t>(w) * 4uz;
        for (int32_t x = 0; x < w; ++x) {
            Gfx::Color const c = bmp.get_pixel(x, y);
            if (want_rgba) {
                dst_row[x * 4 + 0] = c.red();
                dst_row[x * 4 + 1] = c.green();
                dst_row[x * 4 + 2] = c.blue();
                dst_row[x * 4 + 3] = c.alpha();
            } else {
                dst_row[x * 4 + 0] = c.blue();
                dst_row[x * 4 + 1] = c.green();
                dst_row[x * 4 + 2] = c.red();
                dst_row[x * 4 + 3] = c.alpha();
            }
        }
    }

    *out_pixels_malloc = buf;
    *out_width = w;
    *out_height = h;
    return 0;
}

}

extern "C" int mind_web_decode_image_rgba(
    uint8_t const* encoded_bytes,
    size_t encoded_len,
    uint8_t** out_rgba_malloc,
    int32_t* out_width,
    int32_t* out_height)
{
    return decode_image_common(encoded_bytes, encoded_len, true, out_rgba_malloc, out_width, out_height);
}

extern "C" int mind_web_decode_image_bgra(
    uint8_t const* encoded_bytes,
    size_t encoded_len,
    uint8_t** out_bgra_malloc,
    int32_t* out_width,
    int32_t* out_height)
{
    return decode_image_common(encoded_bytes, encoded_len, false, out_bgra_malloc, out_width, out_height);
}
