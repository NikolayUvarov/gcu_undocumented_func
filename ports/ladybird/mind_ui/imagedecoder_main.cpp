/* Ladybird `ImageDecoder` capability-isolated helper for MIND Core (`264-LBD-0003`, Milestones 5.3 & 5.4).
 *
 * Runs with ZERO network, ZERO TLS, and ZERO filesystem capabilities (`CAPS=2/4095`, `MC-3.1`, `MC-3.4`).
 * Decodes untrusted encoded PNG/JPEG/WebP/GIF/BMP bytes in `ImgShm` into RGBA8888/BGRA8888 pixels via
 * `libladybird_mind_imagedecoder.a` (`mind_webview_embed.h`). */

#include "mind_lbd_ipc.h"
#include "../mind_webview_embed.h"

#include <mind/request.h>
#include <netinet/in.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mind_helper.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <unistd.h>

MIND_REQUEST(0U, 64U);
MIND_ABOUT("imagedecoder — Ladybird capability-isolated ImageDecoder helper (264-LBD-0003)");

namespace {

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

} // namespace

int main(int, char**) {
    void* shm_addr = nullptr;
    size_t shm_len = 0;
    if (mind_shm_map_slot(LBD_SLOT_SHM, PROT_READ | PROT_WRITE, &shm_addr, &shm_len) != 0
        || !shm_addr
        || shm_len < LBD_IMG_SHM_BYTES)
    {
        return 10;
    }

    auto* base = static_cast<uint8_t*>(shm_addr);
    auto* hdr = reinterpret_cast<LbdImgHeader*>(base);
    const uint8_t* enc_ptr = base + LBD_IMG_ENC_OFF;
    uint8_t* pix_ptr = base + LBD_IMG_PIX_OFF;

    constexpr uint8_t kIgnoreSlot = 47U;
    for (;;) {
        uint64_t sender = 0, cmd = 0, arg = 0;
        uint32_t badge = 0, flags = 0;
        if (mind_ipc_recv(LBD_SLOT_CMD_EP, kIgnoreSlot, &sender, &badge, &flags, &cmd, &arg, 0) != 0)
            continue;

        switch (cmd) {
        case IMG_CMD_PING:
            mind_ipc_reply(0, 0, 0, static_cast<uint64_t>(getpid()));
            break;

        case IMG_CMD_DECODE: {
            uint32_t enc_len = hdr->encoded_len;
            hdr->status = -1;
            hdr->width = 0;
            hdr->height = 0;
            hdr->pixels_len = 0;
            hdr->error_msg[0] = '\0';

            if (enc_len == 0 || enc_len > LBD_IMG_ENC_CAP) {
                copy_cstr(hdr->error_msg, sizeof(hdr->error_msg), "encoded_len out of bounds");
                mind_ipc_reply(0, 0, static_cast<uint64_t>(-1LL), 0);
                break;
            }

            uint8_t* decoded = nullptr;
            int32_t w = 0, h = 0;
            int rc = (hdr->out_format == LBD_IMG_FMT_BGRA8888)
                ? mind_web_decode_image_bgra(enc_ptr, enc_len, &decoded, &w, &h)
                : mind_web_decode_image_rgba(enc_ptr, enc_len, &decoded, &w, &h);

            if (rc != 0 || !decoded || w <= 0 || h <= 0) {
                if (decoded)
                    free(decoded);
                copy_cstr(hdr->error_msg, sizeof(hdr->error_msg), "image decode failed");
                mind_ipc_reply(0, 0, static_cast<uint64_t>(-2LL), 0);
                break;
            }

            uint64_t total = static_cast<uint64_t>(w) * static_cast<uint64_t>(h) * 4ULL;
            if (total > LBD_IMG_PIX_CAP) {
                free(decoded);
                copy_cstr(hdr->error_msg, sizeof(hdr->error_msg), "decoded bitmap exceeds SHM cap");
                mind_ipc_reply(0, 0, static_cast<uint64_t>(-3LL), 0);
                break;
            }

            memcpy(pix_ptr, decoded, static_cast<size_t>(total));
            free(decoded);

            hdr->status = 0;
            hdr->width = static_cast<uint32_t>(w);
            hdr->height = static_cast<uint32_t>(h);
            hdr->pixels_len = static_cast<uint32_t>(total);
            uint64_t packed_wh = (static_cast<uint64_t>(hdr->width) << 32) | static_cast<uint64_t>(hdr->height);
            mind_ipc_reply(0, 0, 0, packed_wh);
            break;
        }

        case IMG_CMD_PROBE_ISOLATION: {
            hdr->probe_caps_mask = inspect_caps_mask();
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
            hdr->probe_net_denied = (net_failed && (hdr->probe_caps_mask & (LBD_CAP_MASK_NET | LBD_CAP_MASK_TLS)) == 0) ? 1U : 0U;
            mind_ipc_reply(0, 0, hdr->probe_net_denied, hdr->probe_caps_mask);
            break;
        }

        case IMG_CMD_SHUTDOWN:
            mind_ipc_reply(0, 0, 0, 0);
            return 0;

        default:
            mind_ipc_reply(0, 0, ~0ULL, 0);
            break;
        }
    }
}
