#![no_std]
#![no_main]
//! Ladybird native graphical browser UI and multiprocess package Hub for MIND Core (`264-LBD-0003`, Milestones 5.3 & 5.4).
//!
//! - Renders a native MIND browser window inside `wm` (`mind:window@2.1.0` / `SLOT_WINDOW` pixel surface):
//!   Back, Forward, Reload buttons, HTTPS/HTTP security badge, editable address bar with caret, status bar,
//!   and scrollable ARGB32/BGRA32 page pixel viewport.
//! - Spawns `requestserver.elf`, `imagedecoder.elf`, and `webcontent.elf` strictly as attenuated
//!   `MIND-APP-MANIFEST 2` package helpers (`loader.wit` 1.13.0 `begin-helper`, `MC-3.1`, `MC-3.4`):
//!   - `requestserver.elf` receives `SLOT_NETWORK` + `SLOT_TLS` + `LBD_SLOT_CMD_EP` + `LBD_SLOT_SHM`;
//!   - `Hub` drops its own `SLOT_NETWORK` and `SLOT_TLS` capabilities immediately after lending them;
//!   - `webcontent.elf` and `imagedecoder.elf` receive **zero** network, **zero** TLS, and **zero** filesystem
//!     capabilities (`CAPS=3/4095` and `CAPS=2/4095`).
//! - Supervises helper exit notices via `loader::watch` without `SLOT_CONTROL`.

extern crate alloc;

mod ipc_proto;

use alloc::string::String;
use core::fmt::Write;
use ipc_proto::*;
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, CAP_WRITE, ERR_TIMEOUT, KEY_BACKSPACE, KEY_DOWN, KEY_ENTER,
    KEY_ESC, KEY_F1, KEY_LEFT, KEY_PAGE_DOWN, KEY_PAGE_UP, KEY_RIGHT, KEY_UP, MOD_ALT, MOD_CTRL,
    MOD_SHIFT, POINTER_LEFT, POINTER_MIDDLE, POINTER_RIGHT, SLOT_NETWORK, SLOT_TLS,
    SPAWN_MEMORY_ALL,
};
use mind::gfx::Screen;
use mind::idl::{loader, socket, tls as idl_tls};
use mind::input::{self, Input, KeyEvent, Pointer};
use mind::ipc::{self, Endpoint, Message};
use mind::mem::Pages;
use mind::util::FixedBuf;

const CHROME_TOP_H: usize = 40;
const CHROME_BOT_H: usize = 22;
const MIN_WIN_W: usize = 420;
const MIN_WIN_H: usize = 240;
const DEFAULT_WIN_W: usize = 860;
const DEFAULT_WIN_H: usize = 620;
const RECV_IGNORE_SLOT: usize = 47;

const BTN_BACK_X: usize = 8;
const BTN_FWD_X: usize = 42;
const BTN_RELOAD_X: usize = 76;
const BTN_Y: usize = 6;
const BTN_SIZE: usize = 28;
const URL_BAR_X: usize = 112;
const URL_BAR_Y: usize = 6;
const URL_BAR_H: usize = 28;

// Requests a pixel window in `wm`, plus the package's delegated network helper grant (`ladybird/requestserver`) and TLS.
mind::request!(REQUEST_WINDOW | REQUEST_NETWORK | REQUEST_TLS, memory: 768);

struct BrowserHub {
    ep_watch: Endpoint,
    ep_req: Endpoint,
    req_shm: Pages,
    req_pid: u64,
    req_alive: bool,
    ep_img: Endpoint,
    img_shm: Pages,
    img_pid: u64,
    img_alive: bool,
    ep_wc_cmd: Endpoint,
    ep_wc_cb: Endpoint,
    wc_shm: Pages,
    wc_pid: u64,
    wc_alive: bool,
    wc_seq: usize,
    allow_http: bool,
    last_tls_suite: u32,
    url_input: String,
    url_focused: bool,
    held_buttons: u8,
}

fn begin_helper_with_fallback(helper: &str, args: &str, preferred_mib: u16) -> Result<u32, loader::Error> {
    match loader::begin_helper(Endpoint::LOADER, helper, args, preferred_mib) {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(loader::Error::Limit)) | Ok(Err(loader::Error::NoMemory)) => {
            match loader::begin_helper(Endpoint::LOADER, helper, args, SPAWN_MEMORY_ALL as u16) {
                Ok(r) => r,
                Err(_) => Err(loader::Error::Invalid),
            }
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err(loader::Error::Invalid),
    }
}

impl BrowserHub {
    fn launch(allow_http: bool, probe_isolation: bool) -> Result<Self, &'static str> {
        // Optional pre-spawn check: verify that `ladybird.elf` (`Hub`) CANNOT use `ladybird/requestserver`'s grant
        // directly (`socket.wit` 2.17.0 `policy-program` / `grant-admit`, `MC-3.1`, `MC-3.8`), and that this refusal
        // does NOT poison the latch before `requestserver.elf` starts!
        let mut hub_net_denied = true;
        let mut hub_tls_denied = true;
        if probe_isolation {
            if mind::dev::cap_info(SLOT_NETWORK).0 == CAP_KIND_ENDPOINT {
                hub_net_denied = matches!(
                    socket::resolve(Endpoint(SLOT_NETWORK), "pub.mind.test", 0, 0, 500),
                    Ok(Err(socket::Error::Denied))
                ) && matches!(
                    socket::udp_open(Endpoint(SLOT_NETWORK), 0),
                    Ok(Err(socket::Error::Denied))
                );
                if mind::dev::cap_info(SLOT_TLS).0 == CAP_KIND_ENDPOINT {
                    hub_tls_denied = matches!(
                        idl_tls::attach(Endpoint(SLOT_TLS), SLOT_NETWORK),
                        Ok(Err(idl_tls::Error::Denied))
                    );
                }
            }
        }

        let ep_watch = Endpoint::create().map_err(|_| "failed creating ep_watch")?;
        let ep_req = Endpoint::create().map_err(|_| "failed creating ep_req")?;
        let ep_img = Endpoint::create().map_err(|_| "failed creating ep_img")?;
        let ep_wc_cmd = Endpoint::create().map_err(|_| "failed creating ep_wc_cmd")?;
        let ep_wc_cb = Endpoint::create().map_err(|_| "failed creating ep_wc_cb")?;

        let mut req_shm = Pages::new(LBD_REQ_SHM_BYTES).ok_or("out of memory for ReqShm")?;
        let mut img_shm = Pages::new(LBD_IMG_SHM_BYTES).ok_or("out of memory for ImgShm")?;
        let mut wc_shm = Pages::new(LBD_WC_SHM_BYTES).ok_or("out of memory for WcShm")?;

        unsafe {
            (*req_shm.as_mut_slice().as_mut_ptr().cast::<LbdReqHeader>()).magic = LBD_REQ_MAGIC;
            (*img_shm.as_mut_slice().as_mut_ptr().cast::<LbdImgHeader>()).magic = LBD_IMG_MAGIC;
            (*wc_shm.as_mut_slice().as_mut_ptr().cast::<LbdWcHeader>()).magic = LBD_WC_MAGIC;
        }

        // 1. Spawn `requestserver.elf`: lend `LBD_SLOT_CMD_EP`, `LBD_SLOT_SHM`, and `SLOT_NETWORK` + `SLOT_TLS` ONLY here.
        let req_shm_cap = req_shm.share().map_err(|_| "share ReqShm failed")?;
        let s_req = begin_helper_with_fallback("requestserver.elf", "", 48).map_err(|_| "begin_helper requestserver failed")?;
        let _ = loader::watch(Endpoint::LOADER, s_req, ep_watch.0);
        if !matches!(loader::grant(Endpoint::LOADER, s_req, LBD_SLOT_CMD_EP as u8, ep_req.0), Ok(Ok(())))
            || !matches!(loader::grant_memory(Endpoint::LOADER, s_req, LBD_SLOT_SHM as u8, req_shm_cap), Ok(Ok(())))
        {
            let _ = ipc::drop_cap(req_shm_cap);
            let _ = loader::abort(Endpoint::LOADER, s_req);
            return Err("granting IPC/SHM to requestserver failed");
        }
        let _ = ipc::drop_cap(req_shm_cap);
        if mind::dev::cap_info(SLOT_NETWORK).0 == CAP_KIND_ENDPOINT {
            let _ = loader::grant(Endpoint::LOADER, s_req, SLOT_NETWORK as u8, SLOT_NETWORK);
        }
        if mind::dev::cap_info(SLOT_TLS).0 == CAP_KIND_ENDPOINT {
            let _ = loader::grant(Endpoint::LOADER, s_req, SLOT_TLS as u8, SLOT_TLS);
        }
        let req_pid = match loader::commit(Endpoint::LOADER, s_req) {
            Ok(Ok(pid)) => pid,
            _ => {
                let _ = loader::abort(Endpoint::LOADER, s_req);
                return Err("commit requestserver failed");
            }
        };

        // Drop Hub's own copies of `SLOT_NETWORK` and `SLOT_TLS` so `requestserver.elf` is the sole holder (`MC-3.1`).
        let _ = ipc::drop_cap(SLOT_NETWORK);
        let _ = ipc::drop_cap(SLOT_TLS);

        // 2. Spawn `imagedecoder.elf`: ZERO network, ZERO TLS, ZERO filesystem (`CAPS=2/4095`).
        let img_shm_cap = img_shm.share().map_err(|_| "share ImgShm failed")?;
        let s_img = begin_helper_with_fallback("imagedecoder.elf", "", 64).map_err(|_| "begin_helper imagedecoder failed")?;
        let _ = loader::watch(Endpoint::LOADER, s_img, ep_watch.0);
        if !matches!(loader::grant(Endpoint::LOADER, s_img, LBD_SLOT_CMD_EP as u8, ep_img.0), Ok(Ok(())))
            || !matches!(loader::grant_memory(Endpoint::LOADER, s_img, LBD_SLOT_SHM as u8, img_shm_cap), Ok(Ok(())))
        {
            let _ = ipc::drop_cap(img_shm_cap);
            let _ = loader::abort(Endpoint::LOADER, s_img);
            return Err("granting IPC/SHM to imagedecoder failed");
        }
        let _ = ipc::drop_cap(img_shm_cap);
        let img_pid = match loader::commit(Endpoint::LOADER, s_img) {
            Ok(Ok(pid)) => pid,
            _ => {
                let _ = loader::abort(Endpoint::LOADER, s_img);
                return Err("commit imagedecoder failed");
            }
        };

        // 3. Spawn `webcontent.elf`: ZERO network, ZERO TLS, ZERO filesystem (`CAPS=3/4095`).
        let wc_shm_cap = wc_shm.share().map_err(|_| "share WcShm failed")?;
        let wc_cb_send_only = ipc::mint(ep_wc_cb.0, CAP_WRITE, 0, 0).map_err(|_| "mint ep_wc_cb failed")?;
        let s_wc = begin_helper_with_fallback("webcontent.elf", "", SPAWN_MEMORY_ALL as u16)
            .map_err(|_| "begin_helper webcontent failed")?;
        let _ = loader::watch(Endpoint::LOADER, s_wc, ep_watch.0);
        let wc_granted = matches!(loader::grant(Endpoint::LOADER, s_wc, LBD_SLOT_CMD_EP as u8, ep_wc_cmd.0), Ok(Ok(())))
            && matches!(loader::grant(Endpoint::LOADER, s_wc, LBD_SLOT_CB_EP as u8, wc_cb_send_only), Ok(Ok(())))
            && matches!(loader::grant_memory(Endpoint::LOADER, s_wc, LBD_SLOT_SHM as u8, wc_shm_cap), Ok(Ok(())));
        let _ = ipc::drop_cap(wc_cb_send_only);
        let _ = ipc::drop_cap(wc_shm_cap);
        if !wc_granted {
            let _ = loader::abort(Endpoint::LOADER, s_wc);
            return Err("granting IPC/SHM to webcontent failed");
        }
        let wc_pid = match loader::commit(Endpoint::LOADER, s_wc) {
            Ok(Ok(pid)) => pid,
            _ => {
                let _ = loader::abort(Endpoint::LOADER, s_wc);
                return Err("commit webcontent failed");
            }
        };

        mind::println!(
            "[LADYBIRD] HELPERS STARTED REQ={} WC={} IMG={}",
            req_pid,
            wc_pid,
            img_pid
        );

        let mut hub = Self {
            ep_watch,
            ep_req,
            req_shm,
            req_pid,
            req_alive: true,
            ep_img,
            img_shm,
            img_pid,
            img_alive: true,
            ep_wc_cmd,
            ep_wc_cb,
            wc_shm,
            wc_pid,
            wc_alive: true,
            wc_seq: 1,
            allow_http,
            last_tls_suite: 0,
            url_input: String::from("about:ladybird"),
            url_focused: false,
            held_buttons: 0,
        };

        // Handshake ping with all 3 helpers (generous timeout for large piecewise LibWeb ELF + VM init on TCG).
        let _ = hub.ep_req.call_timeout(&Message::new(REQ_CMD_PING, 0), 0, 30_000).map_err(|_| "RequestServer ping timeout")?;
        let _ = hub.ep_img.call_timeout(&Message::new(IMG_CMD_PING, 0), 0, 30_000).map_err(|_| "ImageDecoder ping timeout")?;
        hub.wc_exec(WC_CMD_PING, 60_000)?;

        if probe_isolation {
            let _ = hub.ep_req.call_timeout(&Message::new(REQ_CMD_PROBE_ISOLATION, 0), 0, 15_000);
            let _ = hub.ep_img.call_timeout(&Message::new(IMG_CMD_PROBE_ISOLATION, 0), 0, 15_000);
            let _ = hub.wc_exec(WC_CMD_PROBE_ISOLATION, 20_000);

            let (req_udp_denied, req_priv_denied, req_caps) = {
                let rh = hub.req_header();
                (rh.probe_udp_denied != 0, rh.probe_priv_denied != 0, rh.probe_caps_mask)
            };
            let (img_net_denied, img_caps) = {
                let ih = hub.img_header();
                (ih.probe_net_denied != 0, ih.probe_caps_mask)
            };
            let (wc_net_denied, wc_fs_denied, wc_caps) = {
                let wh = hub.wc_header();
                (wh.probe_net_denied != 0, wh.probe_fs_denied != 0, wh.probe_caps_mask)
            };
            mind::println!(
                "[LADYBIRD] ISOLATION HUB_NET_DENIED={} HUB_TLS_DENIED={} REQ_UDP_DENIED={} REQ_PRIV_DENIED={} REQ_CAPS={:#x} WC_NET_DENIED={} WC_FS_DENIED={} WC_CAPS={:#x} IMG_NET_DENIED={} IMG_CAPS={:#x}",
                hub_net_denied,
                hub_tls_denied,
                req_udp_denied,
                req_priv_denied,
                req_caps,
                wc_net_denied,
                wc_fs_denied,
                wc_caps,
                img_net_denied,
                img_caps,
            );
        }

        Ok(hub)
    }

    fn req_header(&self) -> &LbdReqHeader {
        unsafe { &*self.req_shm.as_slice().as_ptr().cast::<LbdReqHeader>() }
    }

    fn req_header_mut(&mut self) -> &mut LbdReqHeader {
        unsafe { &mut *self.req_shm.as_mut_slice().as_mut_ptr().cast::<LbdReqHeader>() }
    }

    fn img_header(&self) -> &LbdImgHeader {
        unsafe { &*self.img_shm.as_slice().as_ptr().cast::<LbdImgHeader>() }
    }

    fn img_header_mut(&mut self) -> &mut LbdImgHeader {
        unsafe { &mut *self.img_shm.as_mut_slice().as_mut_ptr().cast::<LbdImgHeader>() }
    }

    fn wc_header(&self) -> &LbdWcHeader {
        unsafe { &*self.wc_shm.as_slice().as_ptr().cast::<LbdWcHeader>() }
    }

    fn wc_header_mut(&mut self) -> &mut LbdWcHeader {
        unsafe { &mut *self.wc_shm.as_mut_slice().as_mut_ptr().cast::<LbdWcHeader>() }
    }

    fn poll_exit_notices(&mut self) {
        while let Ok(msg) = self.ep_watch.recv_timeout(RECV_IGNORE_SLOT, 1) {
            if msg.cap_received {
                let _ = ipc::drop_cap(RECV_IGNORE_SLOT);
            }
            if let Some(exit) = msg.exit {
                let role = if exit.pid == self.req_pid {
                    self.req_alive = false;
                    "requestserver"
                } else if exit.pid == self.wc_pid {
                    self.wc_alive = false;
                    "webcontent"
                } else if exit.pid == self.img_pid {
                    self.img_alive = false;
                    "imagedecoder"
                } else {
                    "unknown"
                };
                mind::println!(
                    "[LADYBIRD] HELPER EXIT ROLE={} PID={} REASON={:#x}",
                    role,
                    exit.pid,
                    exit.reason
                );
            }
        }
    }

    fn handle_wc_fetch_callback(&mut self) {
        let (mut method_buf, mut url_buf) = ([0u8; 16], [0u8; 1024]);
        {
            let wh = self.wc_header();
            method_buf.copy_from_slice(&wh.cb_method);
            url_buf.copy_from_slice(&wh.cb_url);
        }
        let allow_http = self.allow_http;
        {
            let rh = self.req_header_mut();
            rh.allow_http = u32::from(allow_http);
            rh.max_redirects = 5;
            rh.timeout_ms = 15_000;
            rh.method.copy_from_slice(&method_buf);
            rh.url.copy_from_slice(&url_buf);
        }

        if !self.req_alive || self.ep_req.call_timeout(&Message::new(REQ_CMD_FETCH, 0), 0, 20_000).is_err() {
            let wh = self.wc_header_mut();
            wh.cb_status_code = -1;
            wh.cb_body_len = 0;
            let _ = ipc::reply(&Message::new(usize::MAX, 0));
            return;
        }

        let (status, body_len, tls_suite, ctype_buf, final_buf) = {
            let rh = self.req_header();
            let mut ctype = [0u8; 128];
            let mut final_u = [0u8; 256];
            ctype.copy_from_slice(&rh.content_type);
            let n = final_u.len() - 1;
            final_u[..n].copy_from_slice(&rh.final_url[..n]);
            (
                rh.status_code,
                (rh.body_len as usize).min(LBD_WC_SCRATCH_CAP),
                rh.tls_suite,
                ctype,
                final_u,
            )
        };
        if tls_suite != 0 {
            self.last_tls_suite = tls_suite;
        }

        if body_len > 0 {
            let src = &self.req_shm.as_slice()[LBD_REQ_BODY_OFF..LBD_REQ_BODY_OFF + body_len];
            let dst = &mut self.wc_shm.as_mut_slice()[LBD_WC_SCRATCH_OFF..LBD_WC_SCRATCH_OFF + body_len];
            dst.copy_from_slice(src);
        }
        {
            let wh = self.wc_header_mut();
            wh.cb_status_code = status;
            wh.cb_body_len = body_len as u32;
            wh.cb_content_type.copy_from_slice(&ctype_buf);
            wh.cb_final_url.copy_from_slice(&final_buf);
        }
        let _ = ipc::reply(&Message::new(status as isize as usize, body_len));
    }

    fn handle_wc_decode_callback(&mut self) {
        let enc_len = (self.wc_header().cb_body_len as usize).min(LBD_IMG_ENC_CAP).min(LBD_WC_SCRATCH_CAP);
        if enc_len == 0 || !self.img_alive {
            let wh = self.wc_header_mut();
            wh.cb_status_code = -1;
            wh.cb_img_w = 0;
            wh.cb_img_h = 0;
            let _ = ipc::reply(&Message::new(usize::MAX, 0));
            return;
        }

        {
            let src = &self.wc_shm.as_slice()[LBD_WC_SCRATCH_OFF..LBD_WC_SCRATCH_OFF + enc_len];
            let dst = &mut self.img_shm.as_mut_slice()[LBD_IMG_ENC_OFF..LBD_IMG_ENC_OFF + enc_len];
            dst.copy_from_slice(src);
            let ih = self.img_header_mut();
            ih.encoded_len = enc_len as u32;
            ih.out_format = LBD_IMG_FMT_RGBA8888;
        }

        if self.ep_img.call_timeout(&Message::new(IMG_CMD_DECODE, 0), 0, 15_000).is_err() {
            let wh = self.wc_header_mut();
            wh.cb_status_code = -2;
            let _ = ipc::reply(&Message::new(usize::MAX, 0));
            return;
        }

        let (status, w, h, pix_len) = {
            let ih = self.img_header();
            (ih.status, ih.width, ih.height, ih.pixels_len as usize)
        };
        if status != 0 || pix_len == 0 || pix_len > LBD_WC_SCRATCH_CAP || pix_len > LBD_IMG_PIX_CAP {
            let wh = self.wc_header_mut();
            wh.cb_status_code = if status != 0 { status } else { -3 };
            wh.cb_img_w = 0;
            wh.cb_img_h = 0;
            let _ = ipc::reply(&Message::new(usize::MAX, 0));
            return;
        }

        {
            let src = &self.img_shm.as_slice()[LBD_IMG_PIX_OFF..LBD_IMG_PIX_OFF + pix_len];
            let dst = &mut self.wc_shm.as_mut_slice()[LBD_WC_SCRATCH_OFF..LBD_WC_SCRATCH_OFF + pix_len];
            dst.copy_from_slice(src);
            let wh = self.wc_header_mut();
            wh.cb_status_code = 0;
            wh.cb_body_len = pix_len as u32;
            wh.cb_img_w = w;
            wh.cb_img_h = h;
        }
        let packed_wh = ((w as usize) << 32) | (h as usize);
        let _ = ipc::reply(&Message::new(0, packed_wh));
    }

    /// Sends `[cmd, seq]` to `webcontent.elf` and services synchronous `CB_REQ_*` callbacks until `[WC_EVT_DONE, seq]`.
    fn wc_exec(&mut self, cmd: usize, timeout_ms: u32) -> Result<(), &'static str> {
        if !self.wc_alive {
            return Err("WebContent helper is not running");
        }
        let seq = self.wc_seq;
        self.wc_seq = self.wc_seq.wrapping_add(1).max(1);
        self.ep_wc_cmd
            .send_timeout(&Message::new(cmd, seq), 5_000)
            .map_err(|_| "sending command to WebContent timed out")?;

        let deadline = mind::time::uptime_ms() as u64 + timeout_ms as u64;
        loop {
            if !self.wc_alive {
                return Err("WebContent helper exited during command");
            }
            let now = mind::time::uptime_ms() as u64;
            if now >= deadline {
                return Err("WebContent command timed out");
            }
            let slice_ms = (deadline - now).min(50).max(1) as u32;
            match self.ep_wc_cb.recv_timeout(RECV_IGNORE_SLOT, slice_ms) {
                Ok(msg) => {
                    if msg.cap_received {
                        let _ = ipc::drop_cap(RECV_IGNORE_SLOT);
                    }
                    match msg.data[0] {
                        CB_REQ_FETCH_RESOURCE if msg.is_call => self.handle_wc_fetch_callback(),
                        CB_REQ_DECODE_IMAGE if msg.is_call => self.handle_wc_decode_callback(),
                        WC_EVT_DONE => {
                            if msg.is_call {
                                let _ = ipc::reply(&Message::new(0, 0));
                            }
                            if msg.data[1] == seq {
                                return Ok(());
                            }
                        }
                        _ => {
                            if msg.is_call {
                                let _ = ipc::reply(&Message::new(usize::MAX, 0));
                            }
                        }
                    }
                }
                Err(mind::Error::Other(ERR_TIMEOUT)) => {
                    self.poll_exit_notices();
                }
                Err(_) => return Err("WebContent callback endpoint error"),
            }
        }
    }

    fn resize_viewport(&mut self, win_w: usize, win_h: usize) {
        let vw = win_w.max(64);
        let vh = win_h.saturating_sub(CHROME_TOP_H + CHROME_BOT_H).max(64);
        {
            let wh = self.wc_header_mut();
            wh.viewport_w = vw as u32;
            wh.viewport_h = vh as u32;
            wh.viewport_stride = (vw * 4) as u32;
        }
        let _ = self.wc_exec(WC_CMD_RESIZE, 45_000);
    }

    fn navigate(&mut self, raw_url: &str) {
        let trimmed = raw_url.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut normalized = String::new();
        if trimmed.starts_with("https://")
            || trimmed.starts_with("http://")
            || trimmed.starts_with("about:")
            || trimmed.starts_with("data:")
        {
            normalized.push_str(trimmed);
        } else {
            normalized.push_str("https://");
            normalized.push_str(trimmed);
        }

        self.last_tls_suite = 0;
        {
            let wh = self.wc_header_mut();
            write_cstr(&mut wh.cmd_url, &normalized);
            wh.input_len = normalized.len() as u32;
        }
        let _ = self.wc_exec(WC_CMD_LOAD_URL, 60_000);
        self.sync_url_bar_from_engine();
        self.log_loaded();
    }

    fn sync_url_bar_from_engine(&mut self) {
        let cur = String::from(read_cstr(&self.wc_header().current_url));
        if !cur.is_empty() {
            self.url_input = cur;
        }
        if let Some(surface) = mind::windowed::surface() {
            let title = read_cstr(&self.wc_header().page_title);
            let mut win_title = FixedBuf::<64>::new();
            if title.is_empty() {
                let _ = write!(win_title, "Ladybird");
            } else {
                let _ = write!(win_title, "{} - Ladybird", title);
            }
            surface.set_title(win_title.as_str());
        }
    }

    fn log_loaded(&self) {
        let wh = self.wc_header();
        mind::println!(
            "[LADYBIRD] LOADED STATUS={} URL={} TITLE=\"{}\" SUBRES={} IMAGES={} TLS_SUITE={:04X} SIZE={}X{}",
            wh.last_status_code,
            read_cstr(&wh.current_url),
            read_cstr(&wh.page_title),
            wh.subresources_loaded,
            wh.images_decoded,
            self.last_tls_suite,
            wh.viewport_w,
            wh.viewport_h,
        );
    }

    fn draw(&self, screen: &Screen) {
        let (w, h) = (screen.width, screen.height);
        // 1. Top browser toolbar (`0..CHROME_TOP_H`).
        screen.fill(0, 0, w, CHROME_TOP_H, 0x001E_2430);
        screen.fill(0, CHROME_TOP_H.saturating_sub(1), w, 1, 0x0036_4156);

        let wh = self.wc_header();
        let draw_btn = |x: usize, label: char, enabled: bool| {
            let bg = if enabled { 0x0032_3F56 } else { 0x0024_2B3A };
            let fg = if enabled { 0x00F0_F4FA } else { 0x006A_768C };
            screen.fill(x, BTN_Y, BTN_SIZE, BTN_SIZE, bg);
            screen.glyph16(x + (BTN_SIZE - 8) / 2, BTN_Y + (BTN_SIZE - 16) / 2, label, fg, None);
        };
        draw_btn(BTN_BACK_X, '<', wh.can_go_back != 0);
        draw_btn(BTN_FWD_X, '>', wh.can_go_forward != 0);
        draw_btn(BTN_RELOAD_X, 'R', true);

        // Address bar (`URL_BAR_X .. w - 10`).
        let bar_w = w.saturating_sub(URL_BAR_X + 10);
        if bar_w > 64 {
            let border = if self.url_focused { 0x005B_9BFF } else { 0x0038_455C };
            screen.fill(URL_BAR_X, URL_BAR_Y, bar_w, URL_BAR_H, border);
            screen.fill(URL_BAR_X + 1, URL_BAR_Y + 1, bar_w - 2, URL_BAR_H - 2, 0x0011_1620);

            let (badge_txt, badge_bg) = if self.url_input.starts_with("https://") {
                ("TLS", 0x0018_633B)
            } else if self.url_input.starts_with("http://") {
                ("HTTP", 0x006B_4E12)
            } else {
                ("APP", 0x0028_4A78)
            };
            let badge_w = badge_txt.len() * 8 + 10;
            screen.fill(URL_BAR_X + 3, URL_BAR_Y + 3, badge_w, URL_BAR_H - 6, badge_bg);
            screen.text16(URL_BAR_X + 8, URL_BAR_Y + 6, badge_txt, 0x00F4_FAF6, None);

            let text_x = URL_BAR_X + 6 + badge_w + 6;
            let max_chars = (URL_BAR_X + bar_w).saturating_sub(text_x + 12) / 8;
            let shown_url = if self.url_input.len() > max_chars && max_chars > 0 {
                &self.url_input[self.url_input.len() - max_chars..]
            } else {
                self.url_input.as_str()
            };
            let drawn = screen.text16(text_x, URL_BAR_Y + 6, shown_url, 0x00E8_EEF7, None);
            if self.url_focused {
                let cx = (text_x + drawn * 8).min(URL_BAR_X + bar_w - 6);
                screen.fill(cx, URL_BAR_Y + 5, 2, 18, 0x0078_B0FF);
            }
        }

        // 2. Content pixel viewport (`CHROME_TOP_H .. h - CHROME_BOT_H`).
        let view_y = CHROME_TOP_H;
        let view_h = h.saturating_sub(CHROME_TOP_H + CHROME_BOT_H);
        let src_w = wh.viewport_w as usize;
        let src_h = wh.viewport_h as usize;
        let copy_w = w.min(src_w);
        let copy_h = view_h.min(src_h);
        if copy_w > 0 && copy_h > 0 && src_w * src_h * 4 <= LBD_WC_PIXELS_CAP {
            let src_pixels = unsafe {
                self.wc_shm
                    .as_slice()
                    .as_ptr()
                    .add(LBD_WC_PIXELS_OFF)
                    .cast::<u32>()
            };
            for row in 0..copy_h {
                for col in 0..copy_w {
                    let px = unsafe { core::ptr::read_volatile(src_pixels.add(row * src_w + col)) } & 0x00FF_FFFF;
                    screen.pixel(col, view_y + row, px);
                }
                if copy_w < w {
                    screen.fill(copy_w, view_y + row, w - copy_w, 1, 0x00FF_FFFF);
                }
            }
        }
        if copy_h < view_h {
            screen.fill(0, view_y + copy_h, w, view_h - copy_h, 0x00FF_FFFF);
        }

        // 3. Bottom status bar (`h - CHROME_BOT_H .. h`).
        let bot_y = h.saturating_sub(CHROME_BOT_H);
        screen.fill(0, bot_y, w, CHROME_BOT_H, 0x0018_1D27);
        screen.fill(0, bot_y, w, 1, 0x002E_384D);

        let mut status_line = FixedBuf::<192>::new();
        let title = read_cstr(&wh.page_title);
        let st = read_cstr(&wh.status_text);
        let _ = write!(
            status_line,
            "HTTP {} | REQ:{} WC:{} IMG:{} | {}",
            wh.last_status_code,
            if self.req_alive { "OK" } else { "DEAD" },
            if self.wc_alive { "OK" } else { "DEAD" },
            if self.img_alive { "OK" } else { "DEAD" },
            if !st.is_empty() { st } else if !title.is_empty() { title } else { "Ready" }
        );
        let max_status_chars = w.saturating_sub(16) / 8;
        let s = status_line.as_str();
        let s_clipped = if s.len() > max_status_chars { &s[..max_status_chars] } else { s };
        screen.text16(8, bot_y + 3, s_clipped, 0x00A9_B6CC, None);

        if let Some(surface) = mind::windowed::surface() {
            surface.set_wants_text(self.url_focused);
        }
        mind::windowed::flush();
    }

    fn set_url_focus(&mut self, focused: bool) {
        self.url_focused = focused;
        if let Some(surface) = mind::windowed::surface() {
            surface.set_wants_text(focused);
        }
    }

    fn handle_pointer(&mut self, p: Pointer, screen: &Screen) -> bool {
        let changed = p.buttons ^ self.held_buttons;
        let left_down = (changed & POINTER_LEFT != 0) && (p.buttons & POINTER_LEFT != 0);
        let left_up = (changed & POINTER_LEFT != 0) && (p.buttons & POINTER_LEFT == 0);
        self.held_buttons = p.buttons;

        let mut dirty = false;
        let view_top = CHROME_TOP_H;
        let view_bot = screen.height.saturating_sub(CHROME_BOT_H);

        if left_down && p.y < view_top {
            if (BTN_Y..BTN_Y + BTN_SIZE).contains(&p.y) {
                if (BTN_BACK_X..BTN_BACK_X + BTN_SIZE).contains(&p.x) {
                    self.set_url_focus(false);
                    if self.wc_header().can_go_back != 0 && self.wc_exec(WC_CMD_BACK, 60_000).is_ok() {
                        self.sync_url_bar_from_engine();
                        self.log_loaded();
                    }
                    return true;
                }
                if (BTN_FWD_X..BTN_FWD_X + BTN_SIZE).contains(&p.x) {
                    self.set_url_focus(false);
                    if self.wc_header().can_go_forward != 0 && self.wc_exec(WC_CMD_FORWARD, 60_000).is_ok() {
                        self.sync_url_bar_from_engine();
                        self.log_loaded();
                    }
                    return true;
                }
                if (BTN_RELOAD_X..BTN_RELOAD_X + BTN_SIZE).contains(&p.x) {
                    self.set_url_focus(false);
                    if self.wc_exec(WC_CMD_RELOAD, 60_000).is_ok() {
                        self.sync_url_bar_from_engine();
                        self.log_loaded();
                    }
                    return true;
                }
                if p.x >= URL_BAR_X {
                    self.set_url_focus(true);
                    return true;
                }
            }
            self.set_url_focus(false);
            return true;
        }

        if p.y >= view_top && p.y < view_bot {
            let vx = p.x as i32;
            let vy = (p.y - view_top) as i32;
            let mods = mind_mods_to_engine(input::modifiers());

            if p.wheel != 0 || p.across != 0 {
                {
                    let wh = self.wc_header_mut();
                    wh.cmd_arg0 = vx;
                    wh.cmd_arg1 = vy;
                    wh.cmd_arg2 = p.across * 40;
                    wh.cmd_arg3 = p.wheel * 48;
                    wh.cmd_modifiers = mods;
                }
                let _ = self.wc_exec(WC_CMD_MOUSE_WHEEL, 10_000);
                dirty = true;
            }

            if left_down || left_up {
                if left_down {
                    self.set_url_focus(false);
                }
                let before_url = String::from(read_cstr(&self.wc_header().current_url));
                {
                    let wh = self.wc_header_mut();
                    wh.cmd_arg0 = vx;
                    wh.cmd_arg1 = vy;
                    wh.cmd_arg2 = 1; // Left button
                    wh.cmd_arg3 = i32::from(left_down);
                    wh.cmd_modifiers = mods;
                }
                if self.wc_exec(WC_CMD_MOUSE_BUTTON, 60_000).is_ok() {
                    self.sync_url_bar_from_engine();
                    let after_url = read_cstr(&self.wc_header().current_url);
                    if !left_down && after_url != before_url.as_str() {
                        mind::println!(
                            "[LADYBIRD] CLICK AT {},{} -> URL={} TITLE=\"{}\"",
                            vx,
                            vy,
                            after_url,
                            read_cstr(&self.wc_header().page_title),
                        );
                        self.log_loaded();
                    }
                }
                dirty = true;
            } else if p.buttons == 0 {
                let mut btns = 0u32;
                if p.buttons & POINTER_LEFT != 0 { btns |= 1; }
                if p.buttons & POINTER_MIDDLE != 0 { btns |= 2; }
                if p.buttons & POINTER_RIGHT != 0 { btns |= 4; }
                {
                    let wh = self.wc_header_mut();
                    wh.cmd_arg0 = vx;
                    wh.cmd_arg1 = vy;
                    wh.cmd_arg2 = btns as i32;
                    wh.cmd_modifiers = mods;
                }
                let _ = self.wc_exec(WC_CMD_MOUSE_MOVE, 5_000);
            }
        }
        dirty
    }

    fn handle_key(&mut self, ev: KeyEvent) -> (bool, bool) {
        if !ev.pressed {
            return (false, false);
        }
        let ctrl = ev.mods & MOD_CTRL != 0;
        let alt = ev.mods & MOD_ALT != 0;

        if ctrl && ev.ch.is_some_and(|c| c.eq_ignore_ascii_case(&'q') || c == '\x11') {
            return (false, true);
        }
        if ctrl && ev.ch.is_some_and(|c| c.eq_ignore_ascii_case(&'l') || c == '\x0c') {
            self.set_url_focus(true);
            return (true, false);
        }
        if (ctrl && ev.ch.is_some_and(|c| c.eq_ignore_ascii_case(&'r') || c == '\x12'))
            || ev.key == KEY_F1 + 4
        {
            self.set_url_focus(false);
            if self.wc_exec(WC_CMD_RELOAD, 25_000).is_ok() {
                self.sync_url_bar_from_engine();
                self.log_loaded();
            }
            return (true, false);
        }
        if alt && ev.key == KEY_LEFT {
            if self.wc_header().can_go_back != 0 && self.wc_exec(WC_CMD_BACK, 20_000).is_ok() {
                self.sync_url_bar_from_engine();
                self.log_loaded();
            }
            return (true, false);
        }
        if alt && ev.key == KEY_RIGHT {
            if self.wc_header().can_go_forward != 0 && self.wc_exec(WC_CMD_FORWARD, 20_000).is_ok() {
                self.sync_url_bar_from_engine();
                self.log_loaded();
            }
            return (true, false);
        }

        if self.url_focused {
            match ev.key {
                KEY_ESC => {
                    self.sync_url_bar_from_engine();
                    self.set_url_focus(false);
                    return (true, false);
                }
                KEY_ENTER => {
                    let target = self.url_input.clone();
                    self.set_url_focus(false);
                    self.navigate(&target);
                    return (true, false);
                }
                KEY_BACKSPACE => {
                    self.url_input.pop();
                    return (true, false);
                }
                _ => {
                    if let Some(ch) = ev.ch {
                        if !ctrl && !alt && ch.is_ascii_graphic() && self.url_input.len() < 1000 {
                            self.url_input.push(ch);
                            return (true, false);
                        }
                    }
                    return (false, false);
                }
            }
        }

        if ev.key == KEY_ESC && !mind::windowed::active() {
            return (false, true);
        }

        // Scroll shortcuts & forwarded content keys.
        let scroll_delta = match ev.key {
            KEY_UP => -48,
            KEY_DOWN => 48,
            KEY_PAGE_UP => -280,
            KEY_PAGE_DOWN => 280,
            _ => 0,
        };
        if scroll_delta != 0 {
            {
                let wh = self.wc_header_mut();
                wh.cmd_arg0 = 16;
                wh.cmd_arg1 = 16;
                wh.cmd_arg2 = 0;
                wh.cmd_arg3 = scroll_delta;
                wh.cmd_modifiers = mind_mods_to_engine(ev.mods);
            }
            let _ = self.wc_exec(WC_CMD_MOUSE_WHEEL, 10_000);
            return (true, false);
        }

        {
            let wh = self.wc_header_mut();
            wh.cmd_arg0 = ev.key as i32;
            wh.cmd_arg1 = ev.ch.map_or(0, |c| c as i32);
            wh.cmd_arg2 = 1;
            wh.cmd_modifiers = mind_mods_to_engine(ev.mods);
        }
        let _ = self.wc_exec(WC_CMD_KEY_EVENT, 10_000);
        self.sync_url_bar_from_engine();
        (true, false)
    }

    fn shutdown(&mut self) {
        if self.wc_alive {
            let _ = self.wc_exec(WC_CMD_SHUTDOWN, 2_000);
            let _ = loader::stop(Endpoint::LOADER, self.wc_pid);
        }
        if self.img_alive {
            let _ = self.ep_img.call_timeout(&Message::new(IMG_CMD_SHUTDOWN, 0), 0, 2_000);
            let _ = loader::stop(Endpoint::LOADER, self.img_pid);
        }
        if self.req_alive {
            let _ = self.ep_req.call_timeout(&Message::new(REQ_CMD_SHUTDOWN, 0), 0, 2_000);
            let _ = loader::stop(Endpoint::LOADER, self.req_pid);
        }
        self.poll_exit_notices();
    }
}

fn mind_mods_to_engine(mods: u8) -> u32 {
    let mut out = 0u32;
    if mods & MOD_ALT != 0 { out |= 1; }
    if mods & MOD_CTRL != 0 { out |= 2; }
    if mods & MOD_SHIFT != 0 { out |= 4; }
    out
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("ladybird — Ladybird graphical web browser in wm with attenuated package helpers (264-LBD-0003).\nUsage: ladybird [url] [--allow-http] [--probe-isolation] [--quit-after-load]\nCtrl+L focus URL bar, Enter go, Alt+Left/Right Back/Forward, F5/Ctrl+R Reload, Ctrl+Q quit.");

    let args = mind::process::args_str();
    let allow_http = args.split_whitespace().any(|w| w == "--allow-http");
    let probe_isolation = args.split_whitespace().any(|w| w == "--probe-isolation");
    let quit_after_load = args.split_whitespace().any(|w| w == "--quit-after-load");
    let initial_url = args
        .split_whitespace()
        .find(|w| !w.starts_with("--"))
        .unwrap_or("about:ladybird");

    let win_info = mind::windowed::pixels(info, DEFAULT_WIN_W, DEFAULT_WIN_H, "Ladybird");
    let Some(mut screen) = Screen::new(win_info) else {
        mind::println!("[LADYBIRD] NO PIXEL SURFACE OR SCREEN AVAILABLE");
        mind::process::exit_with(1);
    };
    input::pointer(true);
    if !mind::windowed::active() {
        input::pointer_area((screen.width, screen.height), 0, 0, screen.width, screen.height);
    }

    let mut hub = match BrowserHub::launch(allow_http, probe_isolation) {
        Ok(h) => h,
        Err(why) => {
            mind::println!("[LADYBIRD] FAILED TO START HELPERS: {}", why);
            mind::process::exit_with(1);
        }
    };

    hub.resize_viewport(screen.width.max(MIN_WIN_W), screen.height.max(MIN_WIN_H));
    hub.navigate(initial_url);
    hub.draw(&screen);

    if quit_after_load {
        mind::time::sleep(100);
        hub.shutdown();
        mind::println!("[LADYBIRD] CLEAN EXIT");
        return;
    }

    loop {
        hub.poll_exit_notices();
        let mut dirty = false;

        if let Some(resized) = mind::windowed::pixels_resized() {
            if let Some(new_screen) = Screen::new(&resized) {
                screen = new_screen;
                hub.resize_viewport(screen.width, screen.height);
                dirty = true;
            }
        }

        while let Some(ev) = input::read_input() {
            match ev {
                Input::Pointer(p) => {
                    if hub.handle_pointer(p, &screen) {
                        dirty = true;
                    }
                }
                Input::Key(k) => {
                    let (changed, quit) = hub.handle_key(k);
                    if quit {
                        hub.shutdown();
                        mind::println!("[LADYBIRD] CLEAN EXIT");
                        return;
                    }
                    if changed {
                        dirty = true;
                    }
                }
            }
        }

        if dirty {
            hub.draw(&screen);
        }
        mind::windowed::wait(50);
    }
}
