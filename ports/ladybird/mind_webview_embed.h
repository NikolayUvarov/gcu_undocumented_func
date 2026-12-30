/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Opaque handle for an embedded Ladybird Web::Page + Compositor instance. */
typedef struct MindWebEngine MindWebEngine;

/* Modifier bitmask shared by mouse and keyboard input calls. */
enum {
    MIND_WEB_MOD_NONE = 0,
    MIND_WEB_MOD_ALT = 1 << 0,
    MIND_WEB_MOD_CTRL = 1 << 1,
    MIND_WEB_MOD_SHIFT = 1 << 2,
    MIND_WEB_MOD_SUPER = 1 << 3,
};

/* Mouse button bitmask matching Ladybird UIEvents::MouseButton values. */
enum {
    MIND_WEB_MOUSE_NONE = 0,
    MIND_WEB_MOUSE_LEFT = 1,
    MIND_WEB_MOUSE_RIGHT = 2,
    MIND_WEB_MOUSE_MIDDLE = 4,
};

/* Synchronous resource response returned by MindWebResourceFetchFn; body is malloc-owned. */
typedef struct MindWebResourceResponse {
    int32_t status_code;
    char content_type[128];
    char final_url[512];
    uint8_t* body;
    size_t body_len;
    char error_message[128];
} MindWebResourceResponse;

/* External resource loader hook; returns 0 when out_resp is populated, non-zero on failure. */
typedef int (*MindWebResourceFetchFn)(
    void* user_ctx,
    const char* method,
    const char* url,
    MindWebResourceResponse* out_resp);

/* External image decode hook; returns 0 and malloc-owned unpremultiplied RGBA8888 pixels on success. */
typedef int (*MindWebImageDecodeFn)(
    void* user_ctx,
    const uint8_t* encoded_bytes,
    size_t encoded_len,
    uint8_t** out_rgba_malloc,
    int32_t* out_width,
    int32_t* out_height);

MindWebEngine* mind_web_engine_create(int32_t width, int32_t height, int allow_local_files);
void mind_web_engine_destroy(MindWebEngine* engine);
int mind_web_engine_resize(MindWebEngine* engine, int32_t width, int32_t height);

void mind_web_engine_set_resource_loader(MindWebEngine* engine, MindWebResourceFetchFn fn, void* user_ctx);
void mind_web_engine_set_image_decoder(MindWebEngine* engine, MindWebImageDecodeFn fn, void* user_ctx);
int mind_web_engine_add_font_data(MindWebEngine* engine, const uint8_t* ttf_bytes, size_t ttf_len);

int mind_web_engine_load_url(MindWebEngine* engine, const char* url);
int mind_web_engine_load_html(MindWebEngine* engine, const char* html_utf8, size_t html_len, const char* base_url);
int mind_web_engine_eval_js(MindWebEngine* engine, const char* js_utf8, size_t js_len, char* out_utf8, size_t out_cap);
int mind_web_engine_tick(MindWebEngine* engine, uint32_t max_iterations);

int mind_web_engine_can_go_back(const MindWebEngine* engine);
int mind_web_engine_can_go_forward(const MindWebEngine* engine);
int mind_web_engine_go_back(MindWebEngine* engine);
int mind_web_engine_go_forward(MindWebEngine* engine);
int mind_web_engine_reload(MindWebEngine* engine);

size_t mind_web_engine_current_url(const MindWebEngine* engine, char* buf, size_t cap);
size_t mind_web_engine_page_title(const MindWebEngine* engine, char* buf, size_t cap);
int32_t mind_web_engine_scroll_y(const MindWebEngine* engine);
int32_t mind_web_engine_content_height(const MindWebEngine* engine);

int mind_web_engine_mouse_move(MindWebEngine* engine, int32_t x, int32_t y, uint32_t buttons, uint32_t modifiers);
int mind_web_engine_mouse_button(MindWebEngine* engine, int32_t x, int32_t y, uint32_t button, int is_down, uint32_t modifiers);
int mind_web_engine_mouse_wheel(MindWebEngine* engine, int32_t x, int32_t y, int32_t wheel_delta_x, int32_t wheel_delta_y, uint32_t modifiers);
int mind_web_engine_key_event(MindWebEngine* engine, uint32_t mind_keycode, uint32_t unicode_codepoint, uint32_t modifiers, int is_down);

int mind_web_engine_render_bgra(MindWebEngine* engine, uint8_t* dst_bgra, size_t dst_stride_bytes, int32_t width, int32_t height);
int mind_web_engine_render_rgba(MindWebEngine* engine, uint8_t* dst_rgba, size_t dst_stride_bytes, int32_t width, int32_t height);
int mind_web_engine_render_png_buffer(MindWebEngine* engine, uint8_t** out_png_malloc, size_t* out_png_len);
int mind_web_engine_render_png_file(MindWebEngine* engine, const char* output_path);

/* Standalone LibGfx/LibImageDecoders pixel decoders for isolated imagedecoder.elf processes. */
int mind_web_decode_image_rgba(
    const uint8_t* encoded_bytes,
    size_t encoded_len,
    uint8_t** out_rgba_malloc,
    int32_t* out_width,
    int32_t* out_height);

int mind_web_decode_image_bgra(
    const uint8_t* encoded_bytes,
    size_t encoded_len,
    uint8_t** out_bgra_malloc,
    int32_t* out_width,
    int32_t* out_height);

#ifdef __cplusplus
}
#endif
