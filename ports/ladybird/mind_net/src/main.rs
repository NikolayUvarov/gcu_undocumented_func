#![no_std]
#![no_main]
//! Ladybird `RequestServer` helper for MIND Core (`264-LBD-0003`, Milestone 5.4).
//! Bound strictly to `browse ladybird/requestserver public tcp 80,443 ...` (`264-NET-0117`, `264-NET-0118`,
//! `MC-3.1`, `MC-11.6`). Resolves hostnames via `socket::resolve` (with raw UDP refused), fetches TLS 1.3 HTTPS
//! verified against `tlsroots.pem` via `SLOT_TLS` (`BADGE_TLS_NO_DEVICE`) and plain HTTP only when explicitly
//! permitted, follows bounded redirects (refusing HTTPS->HTTP downgrades), decodes chunked transfer and
//! gzip/deflate bodies, and returns status, headers, and payload bytes over IPC/SHM to `ladybird.elf` (`Hub`).

extern crate alloc;

#[path = "../../mind_ui/src/ipc_proto.rs"]
mod ipc_proto;

use core::fmt::Write;
use ipc_proto::*;
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, CAP_KIND_MEMORY, SLOT_NETWORK, SLOT_TLS,
};
use mind::http::{self, Connection, Encoding, Local, Method, Transport, Url};
use mind::http_coding;
use mind::idl::socket;
use mind::ipc::{self, Endpoint, Message};
use mind::mem::{Mapping, Pages};
use mind::tls;
use mind::util::FixedBuf;

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const RECV_IGNORE_SLOT: usize = 47;

// Requests console + network + tls when launched standalone for diagnostics; as a `begin-helper` child it receives
// strictly what `ladybird.elf` lends (`SLOT_NETWORK`, `SLOT_TLS`, `LBD_SLOT_CMD_EP`, `LBD_SLOT_SHM`, MC-3.4).
mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_TLS, memory: 48);

enum ActiveTransport {
    Tls { session: u32, timeout_ms: u32 },
    Tcp { handle: u32, timeout_ms: u32 },
}

impl ActiveTransport {
    fn close(&mut self) {
        match *self {
            ActiveTransport::Tls { session, .. } if session != 0 => {
                let _ = tls::close(TLS, session);
            }
            ActiveTransport::Tcp { handle, .. } if handle != 0 => {
                let _ = socket::close(STACK, handle);
            }
            _ => {}
        }
    }
}

impl Drop for ActiveTransport {
    fn drop(&mut self) {
        self.close();
    }
}

impl Transport for ActiveTransport {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        match *self {
            ActiveTransport::Tls { session, timeout_ms } => {
                let deadline = mind::time::uptime_ms() as u64 + timeout_ms as u64;
                let mut off = 0;
                while off < data.len() {
                    let chunk = &data[off..(off + 4096).min(data.len())];
                    match tls::send(TLS, session, chunk) {
                        Ok(Ok(n)) if n > 0 => off += n as usize,
                        Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {
                            if mind::time::uptime_ms() as u64 >= deadline {
                                return Err(http::Error::Transport);
                            }
                            mind::time::sleep(5);
                        }
                        _ => return Err(http::Error::Transport),
                    }
                }
                Ok(())
            }
            ActiveTransport::Tcp { handle, timeout_ms } => {
                let deadline = mind::time::uptime_ms() as u64 + timeout_ms as u64;
                let mut off = 0;
                while off < data.len() {
                    let chunk = &data[off..(off + 4096).min(data.len())];
                    match socket::tcp_send(STACK, handle, chunk) {
                        Ok(Ok(n)) if n > 0 => off += n as usize,
                        Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => {
                            if mind::time::uptime_ms() as u64 >= deadline {
                                return Err(http::Error::Transport);
                            }
                            mind::time::sleep(5);
                        }
                        _ => return Err(http::Error::Transport),
                    }
                }
                Ok(())
            }
        }
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let max_want = buffer.len().min(4096) as u32;
        if max_want == 0 {
            return Ok(0);
        }
        match *self {
            ActiveTransport::Tls { session, timeout_ms } => {
                let deadline = mind::time::uptime_ms() as u64 + timeout_ms as u64;
                loop {
                    match tls::receive(TLS, session, max_want, &mut buffer[..max_want as usize]) {
                        Ok(Ok(n)) => return Ok(n),
                        Ok(Err(tls::Error::Closed)) => return Ok(0),
                        Ok(Err(tls::Error::Again)) => {
                            if mind::time::uptime_ms() as u64 >= deadline {
                                return Err(http::Error::Transport);
                            }
                            mind::time::sleep(5);
                        }
                        _ => return Err(http::Error::Transport),
                    }
                }
            }
            ActiveTransport::Tcp { handle, timeout_ms } => {
                let deadline = mind::time::uptime_ms() as u64 + timeout_ms as u64;
                loop {
                    match socket::tcp_receive(STACK, handle, max_want, &mut buffer[..max_want as usize]) {
                        Ok(Ok(n)) => return Ok(n),
                        Ok(Err(socket::Error::Closed)) => return Ok(0),
                        Ok(Err(socket::Error::Again)) => {
                            if mind::time::uptime_ms() as u64 >= deadline {
                                return Err(http::Error::Transport);
                            }
                            mind::time::sleep(5);
                        }
                        _ => return Err(http::Error::Transport),
                    }
                }
            }
        }
    }
}

fn parse_ipv4(host: &str) -> Option<u32> {
    let mut octets = [0u8; 4];
    let mut parts = host.split('.');
    for octet in octets.iter_mut() {
        *octet = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(octets))
}

fn resolve_host(host: &str, timeout_ms: u32) -> Result<u32, &'static str> {
    if let Some(ip) = parse_ipv4(host) {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, timeout_ms) {
        Ok(Ok(ip)) if ip != 0 => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err("DNS resolution denied by network policy"),
        Ok(Err(socket::Error::NotFound)) => Err("host not found in DNS"),
        Ok(Err(socket::Error::Timeout)) => Err("DNS resolution timed out"),
        _ => Err("DNS resolution failed"),
    }
}

fn parse_method(s: &str) -> Method {
    if s.eq_ignore_ascii_case("HEAD") {
        Method::Head
    } else if s.eq_ignore_ascii_case("POST") {
        Method::Post
    } else if s.eq_ignore_ascii_case("PUT") {
        Method::Put
    } else {
        Method::Get
    }
}

fn default_content_type(path: &str) -> &'static str {
    let clean = path.split('?').next().unwrap_or(path);
    if clean.ends_with(".css") {
        "text/css"
    } else if clean.ends_with(".js") || clean.ends_with(".mjs") {
        "application/javascript"
    } else if clean.ends_with(".png") {
        "image/png"
    } else if clean.ends_with(".jpg") || clean.ends_with(".jpeg") {
        "image/jpeg"
    } else if clean.ends_with(".webp") {
        "image/webp"
    } else if clean.ends_with(".json") {
        "application/json"
    } else if clean.ends_with(".svg") {
        "image/svg+xml"
    } else {
        "text/html"
    }
}

fn execute_fetch(hdr: &mut LbdReqHeader, body_out: &mut [u8]) {
    hdr.status_code = -1;
    hdr.body_len = 0;
    hdr.redirect_count = 0;
    hdr.flags_out = 0;
    hdr.tls_suite = 0;
    hdr.content_type.fill(0);
    hdr.final_url.fill(0);
    hdr.error_msg.fill(0);

    if mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT {
        hdr.status_code = -3;
        write_cstr(&mut hdr.error_msg, "SLOT_NETWORK missing");
        return;
    }

    let allow_http = hdr.allow_http != 0;
    let max_redirects = hdr.max_redirects.min(http::REDIRECTS_MAX);
    let timeout_ms = hdr.timeout_ms.clamp(1000, 30_000);

    let mut method_buf = [0u8; 16];
    method_buf.copy_from_slice(&hdr.method);
    let mut method = parse_method(read_cstr(&method_buf));

    let mut cur_url_buf = [0u8; 1024];
    cur_url_buf.copy_from_slice(&hdr.url);
    let mut cur_url_len = cur_url_buf.iter().position(|&b| b == 0).unwrap_or(cur_url_buf.len());

    let mut redirects = 0u32;
    loop {
        let cur_url_str = match core::str::from_utf8(&cur_url_buf[..cur_url_len]) {
            Ok(s) if !s.is_empty() => s,
            _ => {
                hdr.status_code = -4;
                write_cstr(&mut hdr.error_msg, "invalid UTF-8 URL");
                return;
            }
        };
        let parsed = match Url::parse(cur_url_str) {
            Ok(u) => u,
            Err(_) => {
                hdr.status_code = -4;
                write_cstr(&mut hdr.error_msg, "malformed http/https URL");
                return;
            }
        };

        if !parsed.https && !allow_http {
            hdr.status_code = -2;
            write_cstr(&mut hdr.error_msg, "plain HTTP refused (HTTPS required unless explicitly permitted)");
            return;
        }

        let ip = match resolve_host(parsed.host, timeout_ms) {
            Ok(ip) => ip,
            Err(why) => {
                hdr.status_code = -5;
                write_cstr(&mut hdr.error_msg, why);
                return;
            }
        };

        let transport = if parsed.https {
            if mind::dev::cap_info(SLOT_TLS).0 != CAP_KIND_ENDPOINT {
                hdr.status_code = -3;
                write_cstr(&mut hdr.error_msg, "SLOT_TLS missing for HTTPS");
                return;
            }
            let session = match tls::attach(TLS, SLOT_NETWORK) {
                Ok(Ok(id)) => id,
                Ok(Err(tls::Error::Denied)) => {
                    hdr.status_code = -6;
                    write_cstr(&mut hdr.error_msg, "TLS attach denied (grant PID mismatch)");
                    return;
                }
                _ => {
                    hdr.status_code = -6;
                    write_cstr(&mut hdr.error_msg, "TLS attach failed");
                    return;
                }
            };
            match tls::connect(TLS, session, parsed.host, ip, parsed.port, false, timeout_ms) {
                Ok(Ok(peer)) => {
                    hdr.flags_out |= LBD_REQ_FLAG_TLS_VERIFIED;
                    hdr.tls_suite = peer.suite as u32;
                    ActiveTransport::Tls { session, timeout_ms }
                }
                Ok(Err(err)) => {
                    let _ = tls::close(TLS, session);
                    hdr.status_code = -7;
                    let mut msg = FixedBuf::<128>::new();
                    let _ = write!(msg, "TLS 1.3 connect failed: {:?}", err);
                    write_cstr(&mut hdr.error_msg, msg.as_str());
                    return;
                }
                Err(_) => {
                    let _ = tls::close(TLS, session);
                    hdr.status_code = -7;
                    write_cstr(&mut hdr.error_msg, "TLS service IPC failure");
                    return;
                }
            }
        } else {
            match socket::tcp_connect(STACK, ip, parsed.port, timeout_ms) {
                Ok(Ok(handle)) => ActiveTransport::Tcp { handle, timeout_ms },
                Ok(Err(socket::Error::Denied)) => {
                    hdr.status_code = -6;
                    write_cstr(&mut hdr.error_msg, "TCP connect denied by browse policy");
                    return;
                }
                Ok(Err(err)) => {
                    hdr.status_code = -8;
                    let mut msg = FixedBuf::<128>::new();
                    let _ = write!(msg, "TCP connect failed: {:?}", err);
                    write_cstr(&mut hdr.error_msg, msg.as_str());
                    return;
                }
                Err(_) => {
                    hdr.status_code = -8;
                    write_cstr(&mut hdr.error_msg, "netstack IPC failure");
                    return;
                }
            }
        };

        let mut conn = Connection::new(transport);
        let req_headers = [
            ("Accept", "text/html,text/css,application/javascript,image/png,image/*,*/*;q=0.8"),
            ("Accept-Encoding", "gzip, deflate, identity"),
        ];
        let mut parser = Local;
        let mut resp = match conn.request(method, &parsed, &req_headers, None, &mut parser, true) {
            Ok(r) => r,
            Err(err) => {
                hdr.status_code = -9;
                let mut msg = FixedBuf::<128>::new();
                let _ = write!(msg, "HTTP request failed: {:?}", err);
                write_cstr(&mut hdr.error_msg, msg.as_str());
                return;
            }
        };

        // Check for HTTP redirect (301, 302, 303, 307, 308).
        let mut next_url_buf = [0u8; 1024];
        match http::redirect(&parsed, method, &resp.head, redirects, &mut next_url_buf) {
            Ok(Some(redir)) => {
                if redirects >= max_redirects {
                    hdr.status_code = -10;
                    write_cstr(&mut hdr.error_msg, "redirect limit exceeded");
                    return;
                }
                redirects += 1;
                method = redir.method;
                cur_url_buf.fill(0);
                cur_url_buf[..redir.length].copy_from_slice(&next_url_buf[..redir.length]);
                cur_url_len = redir.length;
                continue;
            }
            Err(_) => {
                hdr.status_code = -10;
                write_cstr(&mut hdr.error_msg, "disallowed or malformed HTTP redirect");
                return;
            }
            Ok(None) => {}
        }

        if resp.head.chunked {
            hdr.flags_out |= LBD_REQ_FLAG_WAS_CHUNKED;
        }
        if matches!(resp.head.encoding, Encoding::Gzip | Encoding::Deflate) {
            hdr.flags_out |= LBD_REQ_FLAG_WAS_COMPRESSED;
        }

        let ctype = if !resp.head.media.is_empty() {
            resp.head.media.as_str()
        } else {
            default_content_type(parsed.path)
        };
        write_cstr(&mut hdr.content_type, ctype);
        write_cstr(&mut hdr.final_url, cur_url_str);
        hdr.redirect_count = redirects;

        let mut written = 0usize;
        let cap = body_out.len();
        match http_coding::decode(&mut resp, cap as u64, &mut |piece| {
            let end = written + piece.len();
            if end > cap {
                return false;
            }
            body_out[written..end].copy_from_slice(piece);
            written = end;
            true
        }) {
            Ok(_) => {
                hdr.status_code = resp.status as i32;
                hdr.body_len = written as u32;
            }
            Err(err) => {
                hdr.status_code = -11;
                let mut msg = FixedBuf::<128>::new();
                let _ = write!(msg, "body decode failed: {:?}", err);
                write_cstr(&mut hdr.error_msg, msg.as_str());
            }
        }
        return;
    }
}

fn probe_isolation(hdr: &mut LbdReqHeader) {
    hdr.probe_caps_mask = current_caps_mask();
    let udp_open_denied = matches!(socket::udp_open(STACK, 0), Ok(Err(socket::Error::Denied)));
    let udp_send_denied = matches!(
        socket::udp_send(STACK, 1, 0x0808_0808, 53, b"x"),
        Ok(Err(socket::Error::Denied))
    );
    hdr.probe_udp_denied = u32::from(udp_open_denied && udp_send_denied);

    let loop_denied = matches!(
        socket::tcp_connect(STACK, 0x7F00_0001, 80, 500),
        Ok(Err(socket::Error::Denied))
    );
    let priv_denied = matches!(
        socket::tcp_connect(STACK, 0x0A00_0202, 80, 500),
        Ok(Err(socket::Error::Denied))
    );
    hdr.probe_priv_denied = u32::from(loop_denied && priv_denied);
}

fn run_helper_loop() -> ! {
    let mapping = match Mapping::new(LBD_SLOT_SHM) {
        Ok(m) if m.len() >= LBD_REQ_SHM_BYTES => m,
        _ => mind::process::exit_with(10),
    };
    let base = mapping.as_ptr::<u8>();
    let ep = Endpoint(LBD_SLOT_CMD_EP);

    loop {
        let Ok(req) = ep.recv(RECV_IGNORE_SLOT) else {
            continue;
        };
        if req.cap_received {
            let _ = ipc::drop_cap(RECV_IGNORE_SLOT);
        }
        if !req.is_call {
            continue;
        }
        let hdr = unsafe { &mut *base.cast::<LbdReqHeader>() };
        let body = unsafe { core::slice::from_raw_parts_mut(base.add(LBD_REQ_BODY_OFF), LBD_REQ_BODY_CAP) };
        match req.data[0] {
            REQ_CMD_PING => {
                let _ = ipc::reply(&Message::new(0, 1));
            }
            REQ_CMD_FETCH => {
                execute_fetch(hdr, body);
                let _ = ipc::reply(&Message::new(hdr.status_code as isize as usize, hdr.body_len as usize));
            }
            REQ_CMD_PROBE_ISOLATION => {
                probe_isolation(hdr);
                let _ = ipc::reply(&Message::new(
                    u32::from(hdr.probe_udp_denied != 0 && hdr.probe_priv_denied != 0) as usize,
                    hdr.probe_caps_mask as usize,
                ));
            }
            REQ_CMD_SHUTDOWN => {
                let _ = ipc::reply(&Message::new(0, 0));
                drop(mapping);
                mind::process::exit_with(0);
            }
            _ => {
                let _ = ipc::reply(&Message::new(usize::MAX, 0));
            }
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("requestserver — Ladybird RequestServer network helper over MIND browse grant and TLS 1.3 (264-LBD-0003).");
    if mind::dev::cap_info(LBD_SLOT_CMD_EP).0 == CAP_KIND_ENDPOINT
        && mind::dev::cap_info(LBD_SLOT_SHM).0 == CAP_KIND_MEMORY
    {
        run_helper_loop();
    }

    // Standalone diagnostic CLI (`run apps:ladybird/requestserver.elf [--allow-http] <url>`).
    let args = mind::process::args_str().trim();
    if args.is_empty() {
        mind::println!("[REQUESTSERVER] STANDALONE USAGE: requestserver [--allow-http] <url>");
        mind::process::exit_with(2);
    }
    let Some(mut pages) = Pages::new(LBD_REQ_SHM_BYTES) else {
        mind::println!("[REQUESTSERVER] OUT OF MEMORY");
        mind::process::exit_with(1);
    };
    let base = pages.as_mut_slice().as_mut_ptr();
    let hdr = unsafe { &mut *base.cast::<LbdReqHeader>() };
    hdr.magic = LBD_REQ_MAGIC;
    hdr.allow_http = u32::from(args.split_whitespace().any(|w| w == "--allow-http"));
    hdr.max_redirects = 5;
    hdr.timeout_ms = 15_000;
    write_cstr(&mut hdr.method, "GET");
    let url = args.split_whitespace().find(|w| !w.starts_with("--")).unwrap_or("");
    write_cstr(&mut hdr.url, url);
    probe_isolation(hdr);
    let body = unsafe { core::slice::from_raw_parts_mut(base.add(LBD_REQ_BODY_OFF), LBD_REQ_BODY_CAP) };
    execute_fetch(hdr, body);
    mind::println!(
        "[REQUESTSERVER] STATUS={} BYTES={} TYPE={} TLS_SUITE={:04X} UDP_DENIED={} PRIV_DENIED={} FINAL={}",
        hdr.status_code,
        hdr.body_len,
        read_cstr(&hdr.content_type),
        hdr.tls_suite,
        hdr.probe_udp_denied != 0,
        hdr.probe_priv_denied != 0,
        read_cstr(&hdr.final_url),
    );
    if hdr.status_code <= 0 {
        mind::println!("[REQUESTSERVER] ERROR: {}", read_cstr(&hdr.error_msg));
        mind::process::exit_with(1);
    }
}
