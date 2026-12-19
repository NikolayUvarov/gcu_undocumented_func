#![no_std]
#![no_main]
//! Standalone parallel-phase `webcontent.elf` helper (`264-LBD-0003`) speaking the exact `LbdWcHeader` IPC/SHM
//! protocol (`LBD_SLOT_CMD_EP`, `LBD_SLOT_CB_EP`, `LBD_SLOT_SHM`) for standalone `wm` + `RequestServer` +
//! `ImageDecoder` verification before `libladybird_mind_engine.a` is linked.

extern crate alloc;

#[path = "../ipc_proto.rs"]
mod ipc_proto;

use alloc::string::String;
use alloc::vec::Vec;
use ipc_proto::*;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_NETWORK, SLOT_VFS};
use mind::gfx::Screen;
use mind::idl::{socket, vfs};
use mind::ipc::{self, Endpoint, Message};
use mind::mem::Mapping;

const RECV_IGNORE_SLOT: usize = 47;

mind::request!(0, memory: 128);

struct LinkBox {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    href: String,
    label: String,
}

struct DecodedImg {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

struct StandaloneEngine {
    history: Vec<String>,
    hist_idx: usize,
    title: String,
    heading: String,
    paragraph: String,
    bg_color: u32,
    fg_color: u32,
    banner_color: u32,
    links: Vec<LinkBox>,
    image: Option<DecodedImg>,
    scroll_y: i32,
}

impl StandaloneEngine {
    fn new() -> Self {
        Self {
            history: Vec::new(),
            hist_idx: 0,
            title: String::from("Ladybird on MIND Core"),
            heading: String::from("Ladybird Browser on MIND Core"),
            paragraph: String::from("Capability-isolated WebContent + ImageDecoder + RequestServer."),
            bg_color: 0x00F5_F7FB,
            fg_color: 0x0016_2033,
            banner_color: 0x001B_44A8,
            links: Vec::new(),
            image: None,
            scroll_y: 0,
        }
    }
}

fn resolve_relative_url(base: &str, rel: &str) -> String {
    if rel.starts_with("https://") || rel.starts_with("http://") || rel.starts_with("about:") {
        return String::from(rel);
    }
    let Some(scheme_end) = base.find("://") else {
        return String::from(rel);
    };
    let rest = &base[scheme_end + 3..];
    let origin_end = rest.find('/').map_or(base.len(), |i| scheme_end + 3 + i);
    let origin = &base[..origin_end];
    if rel.starts_with('/') {
        let mut out = String::from(origin);
        out.push_str(rel);
        return out;
    }
    let dir_end = base.rfind('/').filter(|&i| i >= origin_end).map_or(origin_end, |i| i + 1);
    let mut out = String::from(&base[..dir_end]);
    if !out.ends_with('/') {
        out.push('/');
    }
    out.push_str(rel);
    out
}

fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() == 6 {
        u32::from_str_radix(hex, 16).ok()
    } else if hex.len() == 3 {
        let r = u32::from_str_radix(&hex[0..1], 16).ok()?;
        let g = u32::from_str_radix(&hex[1..2], 16).ok()?;
        let b = u32::from_str_radix(&hex[2..3], 16).ok()?;
        Some(((r * 17) << 16) | ((g * 17) << 8) | (b * 17))
    } else {
        None
    }
}

fn extract_tag_text(html: &str, open: &str, close: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_tag = lower.find(open)?;
    let gt = html[start_tag..].find('>')? + start_tag + 1;
    let end = lower[gt..].find(close)? + gt;
    Some(String::from(html[gt..end].trim()))
}

fn extract_attr_vals(html: &str, tag_prefix: &str, attr: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(idx) = lower[pos..].find(tag_prefix) {
        let tag_start = pos + idx;
        let Some(gt_rel) = lower[tag_start..].find('>') else { break };
        let tag_end = tag_start + gt_rel;
        let tag_slice = &html[tag_start..tag_end];
        let tag_lower = &lower[tag_start..tag_end];
        let pat = alloc::format!("{}=", attr);
        if let Some(a_idx) = tag_lower.find(&pat) {
            let after = &tag_slice[a_idx + pat.len()..].trim_start();
            let val = if let Some(rest) = after.strip_prefix('"') {
                rest.split('"').next().unwrap_or("")
            } else if let Some(rest) = after.strip_prefix('\'') {
                rest.split('\'').next().unwrap_or("")
            } else {
                after.split_whitespace().next().unwrap_or("")
            };
            let mut inner = String::new();
            if tag_prefix == "<a " || tag_prefix == "<a" {
                if let Some(close_rel) = lower[tag_end + 1..].find("</a>") {
                    inner.push_str(html[tag_end + 1..tag_end + 1 + close_rel].trim());
                }
            }
            if !val.is_empty() {
                out.push((String::from(val), inner));
            }
        }
        pos = tag_end + 1;
    }
    out
}

fn apply_css(eng: &mut StandaloneEngine, css: &str) {
    let lower = css.to_ascii_lowercase();
    for rule in lower.split('}') {
        let Some((sel, body)) = rule.split_once('{') else { continue };
        let sel = sel.trim();
        for decl in body.split(';') {
            let Some((prop, val)) = decl.split_once(':') else { continue };
            let prop = prop.trim();
            let val = val.split_whitespace().next().unwrap_or("").trim();
            if let Some(col) = parse_hex_color(val) {
                if sel.contains("body") && (prop == "background" || prop == "background-color") {
                    eng.bg_color = col;
                } else if sel.contains("body") && prop == "color" {
                    eng.fg_color = col;
                } else if (sel.contains("h1") || sel.contains(".banner") || sel.contains("#banner"))
                    && (prop == "background" || prop == "background-color")
                {
                    eng.banner_color = col;
                }
            }
        }
    }
}

fn apply_simple_js(eng: &mut StandaloneEngine, js: &str) {
    // Evaluates `document.title = "..."` and `getElementById(...).textContent = "..."` in standalone mode.
    for line in js.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("document.title") {
            if let Some((_, rhs)) = rest.split_once('=') {
                let s = rhs.trim().trim_end_matches(';').trim().trim_matches('"').trim_matches('\'');
                if !s.is_empty() {
                    eng.title = String::from(s);
                }
            }
        } else if trimmed.contains("textContent") || trimmed.contains("innerText") {
            if let Some((_, rhs)) = trimmed.split_once('=') {
                let s = rhs.trim().trim_end_matches(';').trim().trim_matches('"').trim_matches('\'');
                if !s.is_empty() {
                    eng.paragraph = String::from(s);
                }
            }
        }
    }
}

fn cb_fetch(base: *mut u8, url: &str) -> Option<(i32, String, Vec<u8>)> {
    let hdr = unsafe { &mut *base.cast::<LbdWcHeader>() };
    write_cstr(&mut hdr.cb_method, "GET");
    write_cstr(&mut hdr.cb_url, url);
    hdr.cb_status_code = -1;
    hdr.cb_body_len = 0;
    if Endpoint(LBD_SLOT_CB_EP)
        .call_timeout(&Message::new(CB_REQ_FETCH_RESOURCE, 0), 0, 25_000)
        .is_err()
    {
        return None;
    }
    let status = hdr.cb_status_code;
    let len = hdr.cb_body_len as usize;
    if status <= 0 || len > LBD_WC_SCRATCH_CAP {
        return None;
    }
    let final_u = read_cstr(&hdr.cb_final_url);
    let resolved_url = if final_u.is_empty() { String::from(url) } else { String::from(final_u) };
    let slice = unsafe { core::slice::from_raw_parts(base.add(LBD_WC_SCRATCH_OFF), len) };
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(slice);
    Some((status, resolved_url, out))
}

fn cb_decode_img(base: *mut u8, encoded: &[u8]) -> Option<DecodedImg> {
    if encoded.is_empty() || encoded.len() > LBD_WC_SCRATCH_CAP {
        return None;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(encoded.as_ptr(), base.add(LBD_WC_SCRATCH_OFF), encoded.len());
    }
    let hdr = unsafe { &mut *base.cast::<LbdWcHeader>() };
    hdr.cb_body_len = encoded.len() as u32;
    hdr.cb_status_code = -1;
    if Endpoint(LBD_SLOT_CB_EP)
        .call_timeout(&Message::new(CB_REQ_DECODE_IMAGE, 0), 0, 20_000)
        .is_err()
    {
        return None;
    }
    if hdr.cb_status_code != 0 || hdr.cb_img_w == 0 || hdr.cb_img_h == 0 {
        return None;
    }
    let (w, h) = (hdr.cb_img_w as usize, hdr.cb_img_h as usize);
    let bytes = w * h * 4;
    if bytes > LBD_WC_SCRATCH_CAP {
        return None;
    }
    let slice = unsafe { core::slice::from_raw_parts(base.add(LBD_WC_SCRATCH_OFF), bytes) };
    let mut rgba = Vec::with_capacity(bytes);
    rgba.extend_from_slice(slice);
    Some(DecodedImg { w, h, rgba })
}

fn load_page(eng: &mut StandaloneEngine, base: *mut u8, url: &str, push_history: bool) {
    let hdr = unsafe { &mut *base.cast::<LbdWcHeader>() };
    hdr.subresources_loaded = 0;
    hdr.images_decoded = 0;
    eng.scroll_y = 0;
    eng.links.clear();
    eng.image = None;
    eng.bg_color = 0x00F5_F7FB;
    eng.fg_color = 0x0016_2033;
    eng.banner_color = 0x001B_44A8;

    let (effective_url, html_str) = if url == "about:ladybird" || url == "about:blank" {
        hdr.last_status_code = 200;
        (
            String::from(url),
            String::from("<html><head><title>Ladybird on MIND Core</title></head><body><h1>Ladybird Browser on MIND Core</h1><p>Isolated WebContent, ImageDecoder, and RequestServer helpers ready.</p></body></html>"),
        )
    } else {
        let Some((status, final_url, body)) = cb_fetch(base, url) else {
            hdr.last_status_code = -1;
            write_cstr(&mut hdr.status_text, "RequestServer fetch failed");
            eng.title = String::from("Load Error");
            eng.heading = String::from("Navigation Refused or Failed");
            eng.paragraph = String::from(url);
            return;
        };
        hdr.last_status_code = status;
        (final_url, String::from(core::str::from_utf8(&body).unwrap_or("")))
    };

    if push_history {
        if eng.hist_idx + 1 < eng.history.len() {
            eng.history.truncate(eng.hist_idx + 1);
        }
        eng.history.push(effective_url.clone());
        eng.hist_idx = eng.history.len() - 1;
    }

    write_cstr(&mut hdr.current_url, &effective_url);
    eng.title = extract_tag_text(&html_str, "<title", "</title>").unwrap_or_else(|| String::from("Ladybird"));
    eng.heading = extract_tag_text(&html_str, "<h1", "</h1>").unwrap_or_else(|| eng.title.clone());
    eng.paragraph = extract_tag_text(&html_str, "<p", "</p>").unwrap_or_default();

    if let Some(inline_css) = extract_tag_text(&html_str, "<style", "</style>") {
        apply_css(eng, &inline_css);
    }
    for (href, _) in extract_attr_vals(&html_str, "<link", "href") {
        let css_url = resolve_relative_url(&effective_url, &href);
        if let Some((200, _, css_bytes)) = cb_fetch(base, &css_url) {
            hdr.subresources_loaded += 1;
            if let Ok(css_txt) = core::str::from_utf8(&css_bytes) {
                apply_css(eng, css_txt);
            }
        }
    }

    if let Some(inline_js) = extract_tag_text(&html_str, "<script", "</script>") {
        if !inline_js.is_empty() {
            apply_simple_js(eng, &inline_js);
        }
    }
    for (src, _) in extract_attr_vals(&html_str, "<script", "src") {
        let js_url = resolve_relative_url(&effective_url, &src);
        if let Some((200, _, js_bytes)) = cb_fetch(base, &js_url) {
            hdr.subresources_loaded += 1;
            if let Ok(js_txt) = core::str::from_utf8(&js_bytes) {
                apply_simple_js(eng, js_txt);
            }
        }
    }

    for (src, _) in extract_attr_vals(&html_str, "<img", "src") {
        let img_url = resolve_relative_url(&effective_url, &src);
        if let Some((200, _, img_bytes)) = cb_fetch(base, &img_url) {
            hdr.subresources_loaded += 1;
            if let Some(decoded) = cb_decode_img(base, &img_bytes) {
                hdr.images_decoded += 1;
                eng.image = Some(decoded);
                break;
            }
        }
    }

    let mut link_x = 16i32;
    let mut link_y = 82i32;
    if let Some(ref img) = eng.image {
        link_x = 16 + (img.w as i32) + 16;
    }
    for (href, text) in extract_attr_vals(&html_str, "<a", "href") {
        let resolved = resolve_relative_url(&effective_url, &href);
        let label = if text.is_empty() { resolved.clone() } else { text };
        let box_w = ((label.len() * 8 + 24) as i32).max(140);
        eng.links.push(LinkBox {
            x: link_x,
            y: link_y,
            w: box_w,
            h: 30,
            href: resolved,
            label,
        });
        link_y += 36;
    }

    write_cstr(&mut hdr.page_title, &eng.title);
    write_cstr(&mut hdr.status_text, "Done");
}

fn paint(eng: &mut StandaloneEngine, base: *mut u8) {
    let hdr = unsafe { &mut *base.cast::<LbdWcHeader>() };
    let w = (hdr.viewport_w as usize).max(64);
    let h = (hdr.viewport_h as usize).max(64);
    if w * h * 4 > LBD_WC_PIXELS_CAP {
        return;
    }
    hdr.viewport_stride = (w * 4) as u32;
    hdr.can_go_back = u32::from(eng.hist_idx > 0);
    hdr.can_go_forward = u32::from(!eng.history.is_empty() && eng.hist_idx + 1 < eng.history.len());
    hdr.scroll_y = eng.scroll_y;
    hdr.content_height = 480;

    let fb = unsafe { base.add(LBD_WC_PIXELS_OFF).cast::<u32>() };
    let screen = unsafe { Screen::at(fb, w, h, w) };
    screen.clear(eng.bg_color);

    let y_off = -eng.scroll_y;
    let draw_y = |logical_y: i32| -> Option<usize> {
        let py = logical_y + y_off;
        (py >= 0 && (py as usize) < h).then_some(py as usize)
    };

    // Banner block (`16, 8, w - 32, 34`)
    if let Some(by) = draw_y(8) {
        let bh = 34.min(h.saturating_sub(by));
        screen.fill(16, by, w.saturating_sub(32), bh, eng.banner_color);
        if by + 25 <= h {
            screen.text16(26, by + 9, &eng.heading, 0x00FF_FFFF, None);
        }
    }

    if !eng.paragraph.is_empty() {
        if let Some(py) = draw_y(50) {
            if py + 16 <= h {
                screen.text16(16, py, &eng.paragraph, eng.fg_color, None);
            }
        }
    }

    if let Some(ref img) = eng.image {
        for iy in 0..img.h {
            if let Some(py) = draw_y(76 + iy as i32) {
                for ix in 0..img.w {
                    let px_x = 16 + ix;
                    if px_x < w {
                        let o = (iy * img.w + ix) * 4;
                        let r = img.rgba[o] as u32;
                        let g = img.rgba[o + 1] as u32;
                        let b = img.rgba[o + 2] as u32;
                        screen.pixel(px_x, py, 0xFF00_0000 | (r << 16) | (g << 8) | b);
                    }
                }
            }
        }
    }

    for link in &eng.links {
        if let Some(ly) = draw_y(link.y) {
            let lx = (link.x as usize).min(w.saturating_sub(1));
            let lw = (link.w as usize).min(w.saturating_sub(lx));
            let lh = (link.h as usize).min(h.saturating_sub(ly));
            if lw > 0 && lh > 0 {
                screen.fill(lx, ly, lw, lh, 0x001D_5CE0);
                if ly + 23 <= h {
                    screen.text16((lx + 10).min(w.saturating_sub(1)), ly + 7, &link.label, 0x00FF_FFFF, None);
                }
            }
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("webcontent — Ladybird capability-isolated WebContent helper (264-LBD-0003).");
    let mapping = match Mapping::new(LBD_SLOT_SHM) {
        Ok(m) if m.len() >= LBD_WC_SHM_BYTES => m,
        _ => mind::process::exit_with(10),
    };
    let base = mapping.as_ptr::<u8>();
    let cmd_ep = Endpoint(LBD_SLOT_CMD_EP);
    let cb_ep = Endpoint(LBD_SLOT_CB_EP);
    let mut eng = StandaloneEngine::new();

    loop {
        let Ok(msg) = cmd_ep.recv(RECV_IGNORE_SLOT) else {
            continue;
        };
        if msg.cap_received {
            let _ = ipc::drop_cap(RECV_IGNORE_SLOT);
        }
        let (cmd, seq) = (msg.data[0], msg.data[1]);
        let mut quit = false;

        match cmd {
            WC_CMD_PING => {}
            WC_CMD_RESIZE => paint(&mut eng, base),
            WC_CMD_LOAD_URL => {
                let mut url_buf = [0u8; 1024];
                url_buf.copy_from_slice(&unsafe { &*base.cast::<LbdWcHeader>() }.cmd_url);
                let url = String::from(read_cstr(&url_buf));
                load_page(&mut eng, base, &url, true);
                paint(&mut eng, base);
            }
            WC_CMD_MOUSE_BUTTON => {
                let (mx, my, button, pressed) = {
                    let wh = unsafe { &*base.cast::<LbdWcHeader>() };
                    (wh.cmd_arg0, wh.cmd_arg1, wh.cmd_arg2, wh.cmd_arg3)
                };
                if button == 1 && pressed == 0 {
                    let doc_y = my + eng.scroll_y;
                    let clicked = eng
                        .links
                        .iter()
                        .find(|l| mx >= l.x && mx < l.x + l.w && doc_y >= l.y && doc_y < l.y + l.h)
                        .map(|l| l.href.clone());
                    if let Some(target) = clicked {
                        load_page(&mut eng, base, &target, true);
                    }
                }
                paint(&mut eng, base);
            }
            WC_CMD_MOUSE_WHEEL => {
                let dy = unsafe { &*base.cast::<LbdWcHeader>() }.cmd_arg3;
                eng.scroll_y = (eng.scroll_y + dy).clamp(0, 400);
                paint(&mut eng, base);
            }
            WC_CMD_BACK => {
                if eng.hist_idx > 0 {
                    eng.hist_idx -= 1;
                    let target = eng.history[eng.hist_idx].clone();
                    load_page(&mut eng, base, &target, false);
                    paint(&mut eng, base);
                }
            }
            WC_CMD_FORWARD => {
                if !eng.history.is_empty() && eng.hist_idx + 1 < eng.history.len() {
                    eng.hist_idx += 1;
                    let target = eng.history[eng.hist_idx].clone();
                    load_page(&mut eng, base, &target, false);
                    paint(&mut eng, base);
                }
            }
            WC_CMD_RELOAD => {
                if !eng.history.is_empty() {
                    let target = eng.history[eng.hist_idx].clone();
                    load_page(&mut eng, base, &target, false);
                    paint(&mut eng, base);
                }
            }
            WC_CMD_PROBE_ISOLATION => {
                let wh = unsafe { &mut *base.cast::<LbdWcHeader>() };
                wh.probe_caps_mask = current_caps_mask();
                let no_net = mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT
                    && !matches!(socket::udp_open(Endpoint(SLOT_NETWORK), 0), Ok(Ok(_)));
                let no_fs = mind::dev::cap_info(SLOT_VFS).0 != CAP_KIND_ENDPOINT
                    && mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT
                    && !matches!(vfs::open(Endpoint(SLOT_VFS), 0, "tlsroots.pem", 0), Ok(Ok(_)));
                wh.probe_net_denied = u32::from(no_net && (wh.probe_caps_mask & (LBD_CAP_MASK_NET | LBD_CAP_MASK_TLS)) == 0);
                wh.probe_fs_denied = u32::from(no_fs && (wh.probe_caps_mask & (LBD_CAP_MASK_VFS | LBD_CAP_MASK_FILE)) == 0);
            }
            WC_CMD_SHUTDOWN => {
                quit = true;
            }
            _ => {}
        }

        let _ = cb_ep.send_timeout(&Message::new(WC_EVT_DONE, seq), 5_000);
        if quit {
            drop(mapping);
            mind::process::exit_with(0);
        }
    }
}
