#ifndef _MIND_LADYBIRD_IPC_H
#define _MIND_LADYBIRD_IPC_H

/* Shared IPC and MEM_SHARE wire protocol between Ladybird's native `wm` Hub (`ladybird.elf`)
 * and its attenuated `MIND-APP-MANIFEST 2` package helpers (`requestserver.elf`,
 * `webcontent.elf`, `imagedecoder.elf`) on MIND Core (`264-LBD-0003`, `MC-3.1`, `MC-3.4`). */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define LBD_SLOT_CMD_EP  43U /* Helper receives commands from Hub here. */
#define LBD_SLOT_CB_EP   44U /* WebContent calls/notifies Hub here (CAP_WRITE only). */
#define LBD_SLOT_SHM     45U /* Helper maps shared MEM_SHARE buffer here. */
#define LBD_SLOT_FONT    46U /* Optional read-only font MEM_SHARE lease. */

/* Capability presence bitmask reported by isolation probes (`MC-3.1`). */
#define LBD_CAP_MASK_NET     (1U << 0)
#define LBD_CAP_MASK_TLS     (1U << 1)
#define LBD_CAP_MASK_VFS     (1U << 2)
#define LBD_CAP_MASK_FILE    (1U << 3)
#define LBD_CAP_MASK_WINDOW  (1U << 4)
#define LBD_CAP_MASK_LOADER  (1U << 5)

/* ---------------- 1. RequestServer (`requestserver.elf`) ---------------- */
#define LBD_REQ_MAGIC      0x52515348U /* "RQSH" */
#define LBD_REQ_SHM_BYTES  (4U * 1024U * 1024U)
#define LBD_REQ_BODY_OFF   4096U
#define LBD_REQ_BODY_CAP   (LBD_REQ_SHM_BYTES - LBD_REQ_BODY_OFF)

#define LBD_REQ_FLAG_TLS_VERIFIED   (1U << 0)
#define LBD_REQ_FLAG_WAS_CHUNKED    (1U << 1)
#define LBD_REQ_FLAG_WAS_COMPRESSED (1U << 2)

#define REQ_CMD_PING             1ULL
#define REQ_CMD_FETCH            2ULL
#define REQ_CMD_PROBE_ISOLATION  3ULL
#define REQ_CMD_SHUTDOWN        99ULL

typedef struct LbdReqHeader {
    uint32_t magic;
    uint32_t allow_http;
    uint32_t max_redirects;
    uint32_t timeout_ms;
    int32_t  status_code;
    uint32_t body_len;
    uint32_t redirect_count;
    uint32_t flags_out;
    uint32_t tls_suite;
    uint32_t probe_udp_denied;
    uint32_t probe_priv_denied;
    uint32_t probe_caps_mask;
    char     method[16];
    char     url[1024];
    char     content_type[128];
    char     final_url[512];
    char     error_msg[256];
    uint8_t  reserved[2112];
} LbdReqHeader;

/* ---------------- 2. ImageDecoder (`imagedecoder.elf`) ---------------- */
#define LBD_IMG_MAGIC      0x494D4753U /* "IMGS" */
#define LBD_IMG_SHM_BYTES  (8U * 1024U * 1024U)
#define LBD_IMG_ENC_OFF    4096U
#define LBD_IMG_ENC_CAP    (2U * 1024U * 1024U)
#define LBD_IMG_PIX_OFF    (LBD_IMG_ENC_OFF + LBD_IMG_ENC_CAP)
#define LBD_IMG_PIX_CAP    (LBD_IMG_SHM_BYTES - LBD_IMG_PIX_OFF)

#define LBD_IMG_FMT_RGBA8888 0U
#define LBD_IMG_FMT_BGRA8888 1U

#define IMG_CMD_PING             1ULL
#define IMG_CMD_DECODE           2ULL
#define IMG_CMD_PROBE_ISOLATION  3ULL
#define IMG_CMD_SHUTDOWN        99ULL

typedef struct LbdImgHeader {
    uint32_t magic;
    uint32_t encoded_len;
    uint32_t out_format;
    int32_t  status;
    uint32_t width;
    uint32_t height;
    uint32_t pixels_len;
    uint32_t probe_net_denied;
    uint32_t probe_caps_mask;
    char     error_msg[256];
    uint8_t  reserved[3804];
} LbdImgHeader;

/* ---------------- 3. WebContent (`webcontent.elf`) ---------------- */
#define LBD_WC_MAGIC         0x57435348U /* "WCSH" */
#define LBD_WC_SHM_BYTES     (16U * 1024U * 1024U)
#define LBD_WC_SCRATCH_OFF   4096U
#define LBD_WC_SCRATCH_CAP   ((4U * 1024U * 1024U) - LBD_WC_SCRATCH_OFF)
#define LBD_WC_PIXELS_OFF    (4U * 1024U * 1024U)
#define LBD_WC_PIXELS_CAP    (12U * 1024U * 1024U)

/* Commands sent Hub -> WebContent on `LBD_SLOT_CMD_EP` (`SYSCALL_SEND` `[cmd, seq]`). */
#define WC_CMD_PING              1ULL
#define WC_CMD_RESIZE            2ULL
#define WC_CMD_LOAD_URL          3ULL
#define WC_CMD_LOAD_HTML         4ULL
#define WC_CMD_MOUSE_MOVE        5ULL
#define WC_CMD_MOUSE_BUTTON      6ULL
#define WC_CMD_MOUSE_WHEEL       7ULL
#define WC_CMD_KEY_EVENT         8ULL
#define WC_CMD_BACK              9ULL
#define WC_CMD_FORWARD          10ULL
#define WC_CMD_RELOAD           11ULL
#define WC_CMD_EVAL_JS          12ULL
#define WC_CMD_TICK             13ULL
#define WC_CMD_PROBE_ISOLATION  14ULL
#define WC_CMD_SHUTDOWN         99ULL

/* Callbacks & completion sent WebContent -> Hub on `LBD_SLOT_CB_EP`. */
#define WC_EVT_DONE             100ULL /* `[WC_EVT_DONE, seq]` when command `seq` finished. */
#define CB_REQ_FETCH_RESOURCE   201ULL /* Synchronous call during MindWebResourceFetchFn. */
#define CB_REQ_DECODE_IMAGE     202ULL /* Synchronous call during MindWebImageDecodeFn. */

typedef struct LbdWcHeader {
    uint32_t magic;
    uint32_t viewport_w;
    uint32_t viewport_h;
    uint32_t viewport_stride;
    uint32_t can_go_back;
    uint32_t can_go_forward;
    int32_t  scroll_y;
    int32_t  content_height;
    int32_t  last_status_code;
    uint32_t subresources_loaded;
    uint32_t images_decoded;
    uint32_t probe_net_denied;
    uint32_t probe_fs_denied;
    uint32_t probe_caps_mask;
    int32_t  cmd_arg0;
    int32_t  cmd_arg1;
    int32_t  cmd_arg2;
    int32_t  cmd_arg3;
    uint32_t cmd_modifiers;
    uint32_t input_len;
    char     cmd_url[1024];
    char     current_url[1024];
    char     page_title[256];
    char     status_text[256];
    int32_t  cb_status_code;
    uint32_t cb_body_len;
    uint32_t cb_img_w;
    uint32_t cb_img_h;
    char     cb_method[16];
    char     cb_url[1024];
    char     cb_content_type[128];
    char     cb_final_url[256];
    uint8_t  reserved[16];
} LbdWcHeader;

#ifdef __cplusplus
static_assert(sizeof(LbdReqHeader) == 4096, "LbdReqHeader must be 4096 bytes");
static_assert(sizeof(LbdImgHeader) == 4096, "LbdImgHeader must be 4096 bytes");
static_assert(sizeof(LbdWcHeader) == 4096, "LbdWcHeader must be 4096 bytes");
}
#endif

#endif /* _MIND_LADYBIRD_IPC_H */
