/* Ladybird `WebContent` capability-isolated helper for MIND Core (`264-LBD-0003`, Milestones 5.3 & 5.4).
 *
 * Runs with ZERO network, ZERO TLS, and ZERO filesystem capabilities (`MC-3.1`, `MC-3.4`, `MC-11.1`, `MC-11.8`):
 * - Receives rendering/navigation/input commands from `ladybird.elf` (`Hub`) on `LBD_SLOT_CMD_EP` (`43`).
 * - Routes all external resource fetches (`http://`, `https://`) via `CB_REQ_FETCH_RESOURCE` over
 *   `LBD_SLOT_CB_EP` (`44`) -> `Hub` -> `requestserver.elf`.
 * - Routes all image decodes (PNG/JPEG/WebP/GIF/BMP) via `CB_REQ_DECODE_IMAGE` over
 *   `LBD_SLOT_CB_EP` (`44`) -> `Hub` -> `imagedecoder.elf`.
 * - Renders CPU Skia BGRA32 frames directly into `WcShm` Zone 2 (`LBD_WC_PIXELS_OFF`). */

#include "mind_lbd_ipc.h"
#include "../mind_webview_embed.h"

#include <mind/request.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mind_helper.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>

/* Zero ambient network or filesystem requests; memory quota 384 MiB (bounded by Hub's caller quota). */
MIND_REQUEST(0U, 384U);
MIND_ABOUT("webcontent — Ladybird capability-isolated WebContent engine helper (264-LBD-0003)");

namespace {

constexpr const char* kWelcomeHtml =
    "<!doctype html><html><head><meta charset=\"utf-8\"><title>Ladybird on MIND Core</title>"
    "<style>"
    "body { margin: 0; padding: 32px; background: #f5f7fb; color: #162033; font-family: sans-serif; }"
    ".card { background: #ffffff; border: 2px solid #2a5bd7; padding: 24px; max-width: 680px; }"
    "h1 { color: #1b44a8; margin-top: 0; font-size: 26px; }"
    "p { line-height: 1.45; font-size: 15px; }"
    ".pill { display: inline-block; background: #18633b; color: #ffffff; padding: 4px 10px; font-weight: bold; }"
    "</style></head><body>"
    "<div class=\"card\">"
    "<span class=\"pill\">MC-3.1 ISOLATED</span>"
    "<h1>Ladybird Browser on MIND Core</h1>"
    "<p>WebContent and ImageDecoder run as zero-network, zero-filesystem package helpers; "
    "RequestServer alone holds the browse grant and TLS 1.3 client.</p>"
    "</div></body></html>";

struct WebContentContext {
    uint8_t* shm_base;
    LbdWcHeader* hdr;
    uint8_t* scratch;
    uint8_t* pixels;
    bool awaiting_main_doc;
    char last_requested_doc_url[1024];
    char last_final_doc_url[1024];
};

static void copy_cstr(char* dst, size_t cap, const char* src) {
    if (!dst || cap == 0)
        return;
    memset(dst, 0, cap);
    if (!src)
        return;
    size_t n = strlen(src);
    if (n >= cap)
        n = cap - 1;
    memcpy(dst, src, n);
}

static uint32_t inspect_caps_mask() {
    uint32_t mask = 0;
    const struct {
        uint64_t slot;
        uint32_t bit;
    } checks[] = {
        { MIND_SLOT_NETWORK, LBD_CAP_MASK_NET },
        { MIND_SLOT_TLS,     LBD_CAP_MASK_TLS },
        { MIND_SLOT_VFS,     LBD_CAP_MASK_VFS },
        { MIND_SLOT_FILE,    LBD_CAP_MASK_FILE },
        { MIND_SLOT_WINDOW,  LBD_CAP_MASK_WINDOW },
        { MIND_SLOT_LOADER,  LBD_CAP_MASK_LOADER },
    };
    for (const auto& c : checks) {
        uint32_t kind = 0, rights = 0;
        uint64_t sz = 0;
        if (mind_cap_info(c.slot, &kind, &rights, &sz) == 0 && kind != MIND_CAP_KIND_NONE)
            mask |= c.bit;
    }
    return mask;
}

static int wc_resource_fetch_cb(
    void* userdata,
    const char* method,
    const char* url,
    MindWebResourceResponse* out_resp)
{
    auto* ctx = static_cast<WebContentContext*>(userdata);
    if (!ctx || !url || !out_resp)
        return -1;

    memset(out_resp, 0, sizeof(*out_resp));
    copy_cstr(ctx->hdr->cb_method, sizeof(ctx->hdr->cb_method), (method && method[0]) ? method : "GET");
    copy_cstr(ctx->hdr->cb_url, sizeof(ctx->hdr->cb_url), url);
    ctx->hdr->cb_status_code = -1;
    ctx->hdr->cb_body_len = 0;

    uint64_t out_d0 = 0, out_d1 = 0;
    if (mind_ipc_call(LBD_SLOT_CB_EP, 0, 0, CB_REQ_FETCH_RESOURCE, 0, &out_d0, &out_d1, 25000) != 0) {
        copy_cstr(out_resp->error_message, sizeof(out_resp->error_message), "IPC call to Hub failed");
        return -1;
    }

    int32_t status = ctx->hdr->cb_status_code;
    uint32_t body_len = ctx->hdr->cb_body_len;
    if (status <= 0 || body_len > LBD_WC_SCRATCH_CAP) {
        out_resp->status_code = status;
        copy_cstr(out_resp->error_message, sizeof(out_resp->error_message), "RequestServer refused or failed");
        return -1;
    }

    uint8_t* copy = static_cast<uint8_t*>(malloc(body_len > 0 ? body_len : 1));
    if (!copy)
        return -1;
    if (body_len > 0)
        memcpy(copy, ctx->scratch, body_len);

    out_resp->status_code = status;
    copy_cstr(out_resp->content_type, sizeof(out_resp->content_type), ctx->hdr->cb_content_type);
    copy_cstr(out_resp->final_url, sizeof(out_resp->final_url), ctx->hdr->cb_final_url);
    out_resp->body = copy;
    out_resp->body_len = body_len;

    if (ctx->awaiting_main_doc) {
        ctx->awaiting_main_doc = false;
        copy_cstr(ctx->last_requested_doc_url, sizeof(ctx->last_requested_doc_url), url);
        copy_cstr(
            ctx->last_final_doc_url,
            sizeof(ctx->last_final_doc_url),
            ctx->hdr->cb_final_url[0] ? ctx->hdr->cb_final_url : url);
    } else {
        ctx->hdr->subresources_loaded += 1;
    }
    return 0;
}

static int wc_image_decode_cb(
    void* userdata,
    const uint8_t* encoded,
    size_t encoded_len,
    uint8_t** out_rgba,
    int32_t* out_width,
    int32_t* out_height)
{
    auto* ctx = static_cast<WebContentContext*>(userdata);
    if (!ctx || !encoded || encoded_len == 0 || encoded_len > LBD_WC_SCRATCH_CAP || encoded_len > LBD_IMG_ENC_CAP)
        return -1;

    memcpy(ctx->scratch, encoded, encoded_len);
    ctx->hdr->cb_body_len = static_cast<uint32_t>(encoded_len);
    ctx->hdr->cb_status_code = -1;
    ctx->hdr->cb_img_w = 0;
    ctx->hdr->cb_img_h = 0;

    uint64_t out_d0 = 0, out_d1 = 0;
    if (mind_ipc_call(LBD_SLOT_CB_EP, 0, 0, CB_REQ_DECODE_IMAGE, 0, &out_d0, &out_d1, 20000) != 0)
        return -1;

    uint32_t w = ctx->hdr->cb_img_w;
    uint32_t h = ctx->hdr->cb_img_h;
    uint32_t bytes = ctx->hdr->cb_body_len;
    if (ctx->hdr->cb_status_code != 0 || w == 0 || h == 0 || bytes != w * h * 4U || bytes > LBD_WC_SCRATCH_CAP)
        return -1;

    uint8_t* buf = static_cast<uint8_t*>(malloc(bytes));
    if (!buf)
        return -1;
    memcpy(buf, ctx->scratch, bytes);
    *out_rgba = buf;
    *out_width = static_cast<int32_t>(w);
    *out_height = static_cast<int32_t>(h);
    ctx->hdr->images_decoded += 1;
    return 0;
}

static void sync_and_paint(MindWebEngine* engine, WebContentContext& ctx) {
    if (!engine)
        return;
    mind_web_engine_tick(engine, 32);

    int32_t w = static_cast<int32_t>(ctx.hdr->viewport_w);
    int32_t h = static_cast<int32_t>(ctx.hdr->viewport_h);
    if (w > 0 && h > 0 && static_cast<size_t>(w) * static_cast<size_t>(h) * 4U <= LBD_WC_PIXELS_CAP) {
        ctx.hdr->viewport_stride = static_cast<uint32_t>(w * 4);
        mind_web_engine_render_bgra(engine, ctx.pixels, static_cast<size_t>(w * 4), w, h);
    }

    ctx.hdr->can_go_back = mind_web_engine_can_go_back(engine) ? 1U : 0U;
    ctx.hdr->can_go_forward = mind_web_engine_can_go_forward(engine) ? 1U : 0U;
    ctx.hdr->scroll_y = mind_web_engine_scroll_y(engine);
    ctx.hdr->content_height = mind_web_engine_content_height(engine);

    char cur_url[1024] {};
    mind_web_engine_current_url(engine, cur_url, sizeof(cur_url));
    if (cur_url[0]) {
        if (ctx.last_requested_doc_url[0]
            && strcmp(cur_url, ctx.last_requested_doc_url) == 0
            && ctx.last_final_doc_url[0])
        {
            copy_cstr(ctx.hdr->current_url, sizeof(ctx.hdr->current_url), ctx.last_final_doc_url);
        } else {
            copy_cstr(ctx.hdr->current_url, sizeof(ctx.hdr->current_url), cur_url);
        }
    }
    char title[256] {};
    mind_web_engine_page_title(engine, title, sizeof(title));
    copy_cstr(ctx.hdr->page_title, sizeof(ctx.hdr->page_title), title);
}

} // namespace

int main(int, char**) {
    void* shm_addr = nullptr;
    size_t shm_len = 0;
    if (mind_shm_map_slot(LBD_SLOT_SHM, PROT_READ | PROT_WRITE, &shm_addr, &shm_len) != 0
        || !shm_addr
        || shm_len < LBD_WC_SHM_BYTES)
    {
        return 10;
    }

    WebContentContext ctx {};
    ctx.shm_base = static_cast<uint8_t*>(shm_addr);
    ctx.hdr = reinterpret_cast<LbdWcHeader*>(ctx.shm_base);
    ctx.scratch = ctx.shm_base + LBD_WC_SCRATCH_OFF;
    ctx.pixels = ctx.shm_base + LBD_WC_PIXELS_OFF;

    int32_t init_w = ctx.hdr->viewport_w > 0 ? static_cast<int32_t>(ctx.hdr->viewport_w) : 860;
    int32_t init_h = ctx.hdr->viewport_h > 0 ? static_cast<int32_t>(ctx.hdr->viewport_h) : 558;
    MindWebEngine* engine = mind_web_engine_create(init_w, init_h, 0);
    if (!engine)
        return 11;

    mind_web_engine_set_resource_loader(engine, &wc_resource_fetch_cb, &ctx);
    mind_web_engine_set_image_decoder(engine, &wc_image_decode_cb, &ctx);

    /* Optional read-only shared font lease in LBD_SLOT_FONT (`46`). */
    {
        uint32_t fkind = 0, frights = 0;
        uint64_t fsz = 0;
        if (mind_cap_info(LBD_SLOT_FONT, &fkind, &frights, &fsz) == 0 && fkind == MIND_CAP_KIND_MEMORY && fsz > 0) {
            void* font_addr = nullptr;
            size_t font_len = 0;
            if (mind_shm_map_slot(LBD_SLOT_FONT, PROT_READ, &font_addr, &font_len) == 0 && font_addr && font_len > 0)
                mind_web_engine_add_font_data(engine, static_cast<const uint8_t*>(font_addr), font_len);
        }
    }

    constexpr uint8_t kIgnoreSlot = 47U;
    for (;;) {
        uint64_t sender = 0, cmd = 0, seq = 0;
        uint32_t badge = 0, flags = 0;
        if (mind_ipc_recv(LBD_SLOT_CMD_EP, kIgnoreSlot, &sender, &badge, &flags, &cmd, &seq, 0) != 0)
            continue;

        bool running = true;
        switch (cmd) {
        case WC_CMD_PING:
            break;

        case WC_CMD_RESIZE: {
            int32_t w = static_cast<int32_t>(ctx.hdr->viewport_w);
            int32_t h = static_cast<int32_t>(ctx.hdr->viewport_h);
            if (w > 0 && h > 0) {
                mind_web_engine_resize(engine, w, h);
                sync_and_paint(engine, ctx);
            }
            break;
        }

        case WC_CMD_LOAD_URL: {
            ctx.hdr->subresources_loaded = 0;
            ctx.hdr->images_decoded = 0;
            char url_copy[1024];
            copy_cstr(url_copy, sizeof(url_copy), ctx.hdr->cmd_url);
            if (strcmp(url_copy, "about:ladybird") == 0 || strcmp(url_copy, "about:blank") == 0) {
                ctx.last_requested_doc_url[0] = '\0';
                ctx.last_final_doc_url[0] = '\0';
                const char* html = (strcmp(url_copy, "about:blank") == 0) ? "<!doctype html><html><body></body></html>" : kWelcomeHtml;
                mind_web_engine_load_html(engine, html, strlen(html), "http://ladybird.local/");
                ctx.hdr->last_status_code = 200;
                sync_and_paint(engine, ctx);
                copy_cstr(ctx.hdr->current_url, sizeof(ctx.hdr->current_url), url_copy);
                copy_cstr(ctx.hdr->status_text, sizeof(ctx.hdr->status_text), "Loaded built-in page");
                break;
            } else {
                ctx.awaiting_main_doc = true;
                int rc = mind_web_engine_load_url(engine, url_copy);
                ctx.awaiting_main_doc = false;
                ctx.hdr->last_status_code = (rc == 0) ? (ctx.hdr->cb_status_code > 0 ? ctx.hdr->cb_status_code : 200) : -1;
                if (rc != 0)
                    copy_cstr(ctx.hdr->status_text, sizeof(ctx.hdr->status_text), "Navigation failed");
                else
                    copy_cstr(ctx.hdr->status_text, sizeof(ctx.hdr->status_text), "Done");
            }
            sync_and_paint(engine, ctx);
            break;
        }

        case WC_CMD_LOAD_HTML: {
            size_t len = ctx.hdr->input_len;
            if (len <= LBD_WC_SCRATCH_CAP) {
                ctx.last_requested_doc_url[0] = '\0';
                ctx.last_final_doc_url[0] = '\0';
                char base_copy[1024];
                copy_cstr(base_copy, sizeof(base_copy), ctx.hdr->cmd_url[0] ? ctx.hdr->cmd_url : "http://ladybird.local/");
                mind_web_engine_load_html(engine, reinterpret_cast<const char*>(ctx.scratch), len, base_copy);
                ctx.hdr->last_status_code = 200;
                sync_and_paint(engine, ctx);
            }
            break;
        }

        case WC_CMD_MOUSE_MOVE:
            mind_web_engine_mouse_move(
                engine,
                ctx.hdr->cmd_arg0,
                ctx.hdr->cmd_arg1,
                static_cast<uint32_t>(ctx.hdr->cmd_arg2),
                ctx.hdr->cmd_modifiers);
            break;

        case WC_CMD_MOUSE_BUTTON: {
            int is_down = ctx.hdr->cmd_arg3;
            if (!is_down)
                ctx.awaiting_main_doc = true;
            mind_web_engine_mouse_button(
                engine,
                ctx.hdr->cmd_arg0,
                ctx.hdr->cmd_arg1,
                static_cast<uint32_t>(ctx.hdr->cmd_arg2),
                is_down,
                ctx.hdr->cmd_modifiers);
            if (!is_down) {
                mind_web_engine_tick(engine, 128);
                ctx.awaiting_main_doc = false;
            }
            sync_and_paint(engine, ctx);
            break;
        }

        case WC_CMD_MOUSE_WHEEL:
            mind_web_engine_mouse_wheel(
                engine,
                ctx.hdr->cmd_arg0,
                ctx.hdr->cmd_arg1,
                ctx.hdr->cmd_arg2,
                ctx.hdr->cmd_arg3,
                ctx.hdr->cmd_modifiers);
            sync_and_paint(engine, ctx);
            break;

        case WC_CMD_KEY_EVENT:
            ctx.awaiting_main_doc = true;
            mind_web_engine_key_event(
                engine,
                static_cast<uint32_t>(ctx.hdr->cmd_arg0),
                static_cast<uint32_t>(ctx.hdr->cmd_arg1),
                ctx.hdr->cmd_modifiers,
                ctx.hdr->cmd_arg2);
            mind_web_engine_tick(engine, 64);
            ctx.awaiting_main_doc = false;
            sync_and_paint(engine, ctx);
            break;

        case WC_CMD_BACK:
            ctx.hdr->subresources_loaded = 0;
            ctx.hdr->images_decoded = 0;
            ctx.awaiting_main_doc = true;
            if (mind_web_engine_go_back(engine) == 0)
                sync_and_paint(engine, ctx);
            ctx.awaiting_main_doc = false;
            break;

        case WC_CMD_FORWARD:
            ctx.hdr->subresources_loaded = 0;
            ctx.hdr->images_decoded = 0;
            ctx.awaiting_main_doc = true;
            if (mind_web_engine_go_forward(engine) == 0)
                sync_and_paint(engine, ctx);
            ctx.awaiting_main_doc = false;
            break;

        case WC_CMD_RELOAD:
            ctx.hdr->subresources_loaded = 0;
            ctx.hdr->images_decoded = 0;
            ctx.awaiting_main_doc = true;
            if (mind_web_engine_reload(engine) == 0)
                sync_and_paint(engine, ctx);
            ctx.awaiting_main_doc = false;
            break;

        case WC_CMD_EVAL_JS: {
            size_t len = ctx.hdr->input_len;
            if (len <= LBD_WC_SCRATCH_CAP / 2) {
                char* out_buf = reinterpret_cast<char*>(ctx.scratch + (LBD_WC_SCRATCH_CAP / 2));
                size_t out_cap = LBD_WC_SCRATCH_CAP / 2;
                out_buf[0] = '\0';
                mind_web_engine_eval_js(engine, reinterpret_cast<const char*>(ctx.scratch), len, out_buf, out_cap);
                size_t rlen = strlen(out_buf);
                memmove(ctx.scratch, out_buf, rlen + 1);
                ctx.hdr->input_len = static_cast<uint32_t>(rlen);
                sync_and_paint(engine, ctx);
            }
            break;
        }

        case WC_CMD_TICK:
            sync_and_paint(engine, ctx);
            break;

        case WC_CMD_PROBE_ISOLATION: {
            ctx.hdr->probe_caps_mask = inspect_caps_mask();
            /* Attempt a direct POSIX TCP connect to the public test host AND direct VFS open: both MUST fail (`MC-3.1`, `MC-11.6`). */
            int s = socket(AF_INET, SOCK_STREAM, 0);
            bool net_failed = true;
            if (s >= 0) {
                struct sockaddr_in sa {};
                sa.sin_family = AF_INET;
                sa.sin_port = htons(443);
                sa.sin_addr.s_addr = htonl(0x0B000250U); /* 11.0.2.80 */
                if (connect(s, reinterpret_cast<const struct sockaddr*>(&sa), sizeof(sa)) == 0)
                    net_failed = false;
                close(s);
            }
            FILE* f = fopen("/tlsroots.pem", "rb");
            bool fs_failed = (f == nullptr);
            if (f)
                fclose(f);
            ctx.hdr->probe_net_denied = (net_failed && (ctx.hdr->probe_caps_mask & (LBD_CAP_MASK_NET | LBD_CAP_MASK_TLS)) == 0) ? 1U : 0U;
            ctx.hdr->probe_fs_denied = (fs_failed && (ctx.hdr->probe_caps_mask & (LBD_CAP_MASK_VFS | LBD_CAP_MASK_FILE)) == 0) ? 1U : 0U;
            break;
        }

        case WC_CMD_SHUTDOWN:
            running = false;
            break;

        default:
            break;
        }

        mind_ipc_send(LBD_SLOT_CB_EP, 0, 0, WC_EVT_DONE, seq, 5000);
        if (!running)
            break;
    }

    mind_web_engine_destroy(engine);
    return 0;
}
