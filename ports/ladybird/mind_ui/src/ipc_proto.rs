//! Shared IPC and `MEM_SHARE` wire contract matching `ports/ladybird/mind_ui/mind_lbd_ipc.h` (`264-LBD-0003`).
#![allow(dead_code)]

use mind::abi::{
    CAP_KIND_NONE, SLOT_FILE, SLOT_LOADER, SLOT_NETWORK, SLOT_TLS, SLOT_VFS, SLOT_WINDOW,
};

pub const LBD_SLOT_CMD_EP: usize = 43;
pub const LBD_SLOT_CB_EP: usize = 44;
pub const LBD_SLOT_SHM: usize = 45;
pub const LBD_SLOT_FONT: usize = 46;

pub const LBD_CAP_MASK_NET: u32 = 1 << 0;
pub const LBD_CAP_MASK_TLS: u32 = 1 << 1;
pub const LBD_CAP_MASK_VFS: u32 = 1 << 2;
pub const LBD_CAP_MASK_FILE: u32 = 1 << 3;
pub const LBD_CAP_MASK_WINDOW: u32 = 1 << 4;
pub const LBD_CAP_MASK_LOADER: u32 = 1 << 5;

pub const LBD_REQ_MAGIC: u32 = 0x5251_5348;
pub const LBD_REQ_SHM_BYTES: usize = 4 * 1024 * 1024;
pub const LBD_REQ_BODY_OFF: usize = 4096;
pub const LBD_REQ_BODY_CAP: usize = LBD_REQ_SHM_BYTES - LBD_REQ_BODY_OFF;

pub const LBD_REQ_FLAG_TLS_VERIFIED: u32 = 1 << 0;
pub const LBD_REQ_FLAG_WAS_CHUNKED: u32 = 1 << 1;
pub const LBD_REQ_FLAG_WAS_COMPRESSED: u32 = 1 << 2;

pub const REQ_CMD_PING: usize = 1;
pub const REQ_CMD_FETCH: usize = 2;
pub const REQ_CMD_PROBE_ISOLATION: usize = 3;
pub const REQ_CMD_SHUTDOWN: usize = 99;

#[repr(C)]
pub struct LbdReqHeader {
    pub magic: u32,
    pub allow_http: u32,
    pub max_redirects: u32,
    pub timeout_ms: u32,
    pub status_code: i32,
    pub body_len: u32,
    pub redirect_count: u32,
    pub flags_out: u32,
    pub tls_suite: u32,
    pub probe_udp_denied: u32,
    pub probe_priv_denied: u32,
    pub probe_caps_mask: u32,
    pub method: [u8; 16],
    pub url: [u8; 1024],
    pub content_type: [u8; 128],
    pub final_url: [u8; 512],
    pub error_msg: [u8; 256],
    pub reserved: [u8; 2112],
}

const _: () = assert!(core::mem::size_of::<LbdReqHeader>() == 4096);

pub const LBD_IMG_MAGIC: u32 = 0x494D_4753;
pub const LBD_IMG_SHM_BYTES: usize = 8 * 1024 * 1024;
pub const LBD_IMG_ENC_OFF: usize = 4096;
pub const LBD_IMG_ENC_CAP: usize = 2 * 1024 * 1024;
pub const LBD_IMG_PIX_OFF: usize = LBD_IMG_ENC_OFF + LBD_IMG_ENC_CAP;
pub const LBD_IMG_PIX_CAP: usize = LBD_IMG_SHM_BYTES - LBD_IMG_PIX_OFF;

pub const LBD_IMG_FMT_RGBA8888: u32 = 0;
pub const LBD_IMG_FMT_BGRA8888: u32 = 1;

pub const IMG_CMD_PING: usize = 1;
pub const IMG_CMD_DECODE: usize = 2;
pub const IMG_CMD_PROBE_ISOLATION: usize = 3;
pub const IMG_CMD_SHUTDOWN: usize = 99;

#[repr(C)]
pub struct LbdImgHeader {
    pub magic: u32,
    pub encoded_len: u32,
    pub out_format: u32,
    pub status: i32,
    pub width: u32,
    pub height: u32,
    pub pixels_len: u32,
    pub probe_net_denied: u32,
    pub probe_caps_mask: u32,
    pub error_msg: [u8; 256],
    pub reserved: [u8; 3804],
}

const _: () = assert!(core::mem::size_of::<LbdImgHeader>() == 4096);

pub const LBD_WC_MAGIC: u32 = 0x5743_5348;
pub const LBD_WC_SHM_BYTES: usize = 16 * 1024 * 1024;
pub const LBD_WC_SCRATCH_OFF: usize = 4096;
pub const LBD_WC_SCRATCH_CAP: usize = (4 * 1024 * 1024) - LBD_WC_SCRATCH_OFF;
pub const LBD_WC_PIXELS_OFF: usize = 4 * 1024 * 1024;
pub const LBD_WC_PIXELS_CAP: usize = 12 * 1024 * 1024;

pub const WC_CMD_PING: usize = 1;
pub const WC_CMD_RESIZE: usize = 2;
pub const WC_CMD_LOAD_URL: usize = 3;
pub const WC_CMD_LOAD_HTML: usize = 4;
pub const WC_CMD_MOUSE_MOVE: usize = 5;
pub const WC_CMD_MOUSE_BUTTON: usize = 6;
pub const WC_CMD_MOUSE_WHEEL: usize = 7;
pub const WC_CMD_KEY_EVENT: usize = 8;
pub const WC_CMD_BACK: usize = 9;
pub const WC_CMD_FORWARD: usize = 10;
pub const WC_CMD_RELOAD: usize = 11;
pub const WC_CMD_EVAL_JS: usize = 12;
pub const WC_CMD_TICK: usize = 13;
pub const WC_CMD_PROBE_ISOLATION: usize = 14;
pub const WC_CMD_SHUTDOWN: usize = 99;

pub const WC_EVT_DONE: usize = 100;
pub const CB_REQ_FETCH_RESOURCE: usize = 201;
pub const CB_REQ_DECODE_IMAGE: usize = 202;

#[repr(C)]
pub struct LbdWcHeader {
    pub magic: u32,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub viewport_stride: u32,
    pub can_go_back: u32,
    pub can_go_forward: u32,
    pub scroll_y: i32,
    pub content_height: i32,
    pub last_status_code: i32,
    pub subresources_loaded: u32,
    pub images_decoded: u32,
    pub probe_net_denied: u32,
    pub probe_fs_denied: u32,
    pub probe_caps_mask: u32,
    pub cmd_arg0: i32,
    pub cmd_arg1: i32,
    pub cmd_arg2: i32,
    pub cmd_arg3: i32,
    pub cmd_modifiers: u32,
    pub input_len: u32,
    pub cmd_url: [u8; 1024],
    pub current_url: [u8; 1024],
    pub page_title: [u8; 256],
    pub status_text: [u8; 256],
    pub cb_status_code: i32,
    pub cb_body_len: u32,
    pub cb_img_w: u32,
    pub cb_img_h: u32,
    pub cb_method: [u8; 16],
    pub cb_url: [u8; 1024],
    pub cb_content_type: [u8; 128],
    pub cb_final_url: [u8; 256],
    pub reserved: [u8; 16],
}

const _: () = assert!(core::mem::size_of::<LbdWcHeader>() == 4096);

pub fn write_cstr(dst: &mut [u8], src: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let n = src.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&src.as_bytes()[..n]);
}

pub fn read_cstr(buf: &[u8]) -> &str {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    match core::str::from_utf8(&buf[..end]) {
        Ok(s) => s,
        Err(e) => core::str::from_utf8(&buf[..e.valid_up_to()]).unwrap_or(""),
    }
}

pub fn current_caps_mask() -> u32 {
    let mut mask = 0u32;
    let checks = [
        (SLOT_NETWORK, LBD_CAP_MASK_NET),
        (SLOT_TLS, LBD_CAP_MASK_TLS),
        (SLOT_VFS, LBD_CAP_MASK_VFS),
        (SLOT_FILE, LBD_CAP_MASK_FILE),
        (SLOT_WINDOW, LBD_CAP_MASK_WINDOW),
        (SLOT_LOADER, LBD_CAP_MASK_LOADER),
    ];
    for (slot, bit) in checks {
        if mind::dev::cap_info(slot).0 != CAP_KIND_NONE {
            mask |= bit;
        }
    }
    mask
}
