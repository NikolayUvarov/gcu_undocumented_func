//! Capability-isolated `SLOT_TLS` (`mind:tls@2.0.0`) bridge for `ports/openssl` (`libssl.a`, 650-DEV-0015).
//!
//! When a ported POSIX program holds `MIND_REQUEST_TLS` (`SLOT_TLS`) and `MIND_REQUEST_NETWORK` (`SLOT_NETWORK`) and
//! uses `SSL_CTX_set_default_verify_paths` over a connected POSIX TCP socket FD, `libssl` delegates the TLS 1.3
//! handshake, `/tlsroots.pem` root verification, and record encryption to MIND Core's isolated `tls` boot service.
//! Custom `CAfile` (`SSL_CTX_load_verify_locations` / `CURLOPT_CAINFO`) and in-memory `BIO` streams execute in
//! `ports/openssl`'s own `#![forbid(unsafe_code)]` RFC 8446 TLS 1.3 engine directly over the FD or `BIO`.

use core::ffi::{c_char, c_int};
use core::slice;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_NETWORK, SLOT_TLS};
use mind::idl::{socket, tls};
use mind::ipc::Endpoint;

use crate::fd::{io_state, DescKind, FdEntry, SockProto};
use crate::string_c::c_str_slice;

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS_EP: Endpoint = Endpoint(SLOT_TLS);

pub const MIND_TLS_OK: c_int = 0;
pub const MIND_TLS_ERR_IO: c_int = -1;
pub const MIND_TLS_ERR_CERT: c_int = -2;
pub const MIND_TLS_ERR_HANDSHAKE: c_int = -3;
pub const MIND_TLS_ERR_TIMEOUT: c_int = -4;
pub const MIND_TLS_ERR_NOT_SOCKET: c_int = -5;

#[no_mangle]
pub extern "C" fn __mind_posix_tls_available() -> c_int {
    let has_tls = mind::dev::cap_info(SLOT_TLS).0 == CAP_KIND_ENDPOINT;
    let has_net = mind::dev::cap_info(SLOT_NETWORK).0 == CAP_KIND_ENDPOINT;
    c_int::from(has_tls && has_net)
}

fn map_tls_err(err: tls::Error) -> c_int {
    match err {
        tls::Error::Certificate | tls::Error::NoRoots => MIND_TLS_ERR_CERT,
        tls::Error::Handshake => MIND_TLS_ERR_HANDSHAKE,
        tls::Error::Timeout => MIND_TLS_ERR_TIMEOUT,
        _ => MIND_TLS_ERR_IO,
    }
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_tls_connect_fd(
    fd: c_int,
    server_name: *const c_char,
    timeout_ms: u32,
    out_session: *mut u32,
) -> c_int {
    if out_session.is_null() || __mind_posix_tls_available() == 0 {
        return MIND_TLS_ERR_IO;
    }
    let sock_rc = match io_state().get(fd) {
        Some(FdEntry {
            kind: DescKind::Socket(s),
            ..
        }) => s.clone(),
        _ => return MIND_TLS_ERR_NOT_SOCKET,
    };

    let (ip_host, port_host, old_tcp) = {
        let mut s = sock_rc.borrow_mut();
        if s.proto != SockProto::Tcp {
            return MIND_TLS_ERR_NOT_SOCKET;
        }
        let Some((ip, port)) = s.peer else {
            return MIND_TLS_ERR_NOT_SOCKET;
        };
        (ip, port, s.handle.take())
    };

    // Release the pre-TLS raw TCP socket so `SLOT_TLS` opens the single TLS-wrapped flow on `SLOT_NETWORK`.
    if let Some(h) = old_tcp {
        let _ = socket::close(STACK, h);
    }

    let mut fallback_ip_buf = [0u8; 20];
    let verify_name: &str = if !server_name.is_null() {
        match c_str_slice(server_name) {
            Some(s) if !s.is_empty() && s.len() <= 253 => s,
            _ => return MIND_TLS_ERR_CERT,
        }
    } else {
        let oct = ip_host.to_be_bytes();
        let formatted = alloc::format!("{}.{}.{}.{}", oct[0], oct[1], oct[2], oct[3]);
        let n = formatted.len().min(fallback_ip_buf.len());
        fallback_ip_buf[..n].copy_from_slice(&formatted.as_bytes()[..n]);
        core::str::from_utf8(&fallback_ip_buf[..n]).unwrap_or("0.0.0.0")
    };

    let session = match tls::attach(TLS_EP, SLOT_NETWORK) {
        Ok(Ok(id)) => id,
        Ok(Err(e)) => return map_tls_err(e),
        Err(_) => return MIND_TLS_ERR_IO,
    };

    let bounded_ms = if timeout_ms == 0 {
        30_000
    } else {
        timeout_ms.clamp(100, 60_000)
    };

    match mind::tls::connect(
        TLS_EP,
        session,
        verify_name,
        ip_host,
        port_host,
        false,
        bounded_ms,
    ) {
        Ok(Ok(_peer)) => {
            *out_session = session;
            MIND_TLS_OK
        }
        Ok(Err(e)) => {
            let _ = tls::close(TLS_EP, session);
            map_tls_err(e)
        }
        Err(_) => {
            let _ = tls::close(TLS_EP, session);
            MIND_TLS_ERR_IO
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_tls_write(
    session: u32,
    buf: *const u8,
    len: usize,
    timeout_ms: u32,
) -> isize {
    if len == 0 {
        return 0;
    }
    if buf.is_null() {
        return -1;
    }
    let data = slice::from_raw_parts(buf, len);
    let wait_ms = if timeout_ms == 0 { 30_000 } else { timeout_ms as usize };
    let deadline = mind::time::uptime_ms().saturating_add(wait_ms);
    let mut sent = 0usize;
    while sent < len {
        let chunk_end = len.min(sent + 4096);
        match tls::send(TLS_EP, session, &data[sent..chunk_end]) {
            Ok(Ok(n)) if n > 0 => {
                sent += n as usize;
            }
            Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {
                if mind::time::uptime_ms() >= deadline {
                    return if sent > 0 { sent as isize } else { -1 };
                }
                mind::time::sleep(2);
            }
            _ => return if sent > 0 { sent as isize } else { -1 },
        }
    }
    sent as isize
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_tls_read(
    session: u32,
    buf: *mut u8,
    len: usize,
    timeout_ms: u32,
) -> isize {
    if len == 0 {
        return 0;
    }
    if buf.is_null() {
        return -1;
    }
    let out = slice::from_raw_parts_mut(buf, len);
    let ask_len = len.min(4096) as u32;
    let wait_ms = if timeout_ms == 0 { 30_000 } else { timeout_ms as usize };
    let deadline = mind::time::uptime_ms().saturating_add(wait_ms);
    loop {
        match tls::receive(TLS_EP, session, ask_len, &mut out[..ask_len as usize]) {
            Ok(Ok(n)) if n > 0 => return n as isize,
            Ok(Err(tls::Error::Closed)) => return 0,
            Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {
                if mind::time::uptime_ms() >= deadline {
                    return -1;
                }
                mind::time::sleep(2);
            }
            _ => return -1,
        }
    }
}

#[no_mangle]
pub extern "C" fn __mind_posix_tls_close(session: u32) -> c_int {
    match tls::close(TLS_EP, session) {
        Ok(Ok(())) => 0,
        _ => -1,
    }
}
