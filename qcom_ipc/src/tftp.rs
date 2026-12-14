//! Qualcomm TFTP over QRTR (`tqftpserv`, service 4096, version 1, instance 0) (100005-MOB-0045).
//! Serves read-only firmware files (e.g. `wlanmdsp.mbn`) over QRTR using RFC 1350/2347 plus Qualcomm's
//! `rsize`, `seek`, `wsize`, `timeoutms` options and error code 9 (end of transfer). WRQ probes under /readwrite/ discard their payload.
//! Layout follows BSD-3-Clause `linux-msm/tqftpserv` (layouts/options only).
#![allow(dead_code)]

use crate::qrtr::encode_instance;

pub const SERVICE_ID: u32 = 4096;
pub const INSTANCE_WORD: u32 = encode_instance(1, 0);
pub const DEFAULT_PORT: u32 = 4096;

pub const OP_RRQ: u16 = 1;
pub const OP_WRQ: u16 = 2;
pub const OP_DATA: u16 = 3;
pub const OP_ACK: u16 = 4;
pub const OP_ERROR: u16 = 5;
pub const OP_OACK: u16 = 6;

pub const ERR_NOT_FOUND: u16 = 1;
pub const ERR_ACCESS_VIOLATION: u16 = 2;
pub const ERR_ILLEGAL_OP: u16 = 4;
pub const ERR_BAD_OPTIONS: u16 = 8;
pub const ERR_END_OF_TRANSFER: u16 = 9;

pub const DEFAULT_BLKSIZE: usize = 512;
pub const MAX_BLKSIZE: usize = 16384;
pub const MAX_WSIZE: usize = 64;
pub const MAX_SESSIONS: usize = 4;
pub const MAX_PATH: usize = 128;

pub const READONLY_FW_PREFIX: &str = "/readonly/firmware/image/";
pub const READONLY_VENDOR_FW_PREFIX: &str = "/readonly/vendor/firmware_mnt/image/";
pub const READWRITE_SINK_PREFIX: &str = "/readwrite/";

/// Read-only firmware file provider for the TFTP server (e.g. MIND's VFS `data/firmware/qcom/jr510/`).
pub trait FileStore {
    fn size(&mut self, path: &str) -> Option<usize>;
    fn read_at(&mut self, path: &str, offset: usize, out: &mut [u8]) -> Option<usize>;
}

fn is_safe_filename(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains("..")
        && !name.bytes().any(|b| b == b'/' || b == b'\\' || b == 0)
}

/// Maps `/readonly/vendor/firmware_mnt/image/<name>` or `/readonly/firmware/image/<name>` to
/// `<local_prefix><name>`, rejecting traversal (`..`, `/`, `\`, NUL).
pub fn map_readonly_firmware_path<'a>(req_path: &str, local_prefix: &str, out: &'a mut [u8]) -> Option<&'a str> {
    let name = req_path
        .strip_prefix(READONLY_VENDOR_FW_PREFIX)
        .or_else(|| req_path.strip_prefix(READONLY_FW_PREFIX))?;
    if !is_safe_filename(name) { return None; }
    let total = local_prefix.len() + name.len();
    if total > out.len() { return None; }
    out[..local_prefix.len()].copy_from_slice(local_prefix.as_bytes());
    out[local_prefix.len()..total].copy_from_slice(name.as_bytes());
    core::str::from_utf8(&out[..total]).ok()
}

/// Checks whether a WRQ path targets the RAM-only `/readwrite/<name>` sink (e.g. modem `server_check.txt` probe).
/// Never writes to persistent storage; rejects any path outside `/readwrite/` or with traversal.
pub fn is_readwrite_sink_path(req_path: &str) -> bool {
    req_path.strip_prefix(READWRITE_SINK_PREFIX).map_or(false, is_safe_filename)
}

/// One active TFTP session (either read-only RRQ or RAM-discard WRQ) bound to an ephemeral local QRTR port.
#[derive(Clone, Copy)]
struct Session {
    active: bool,
    is_write_sink: bool,
    local_port: u32,
    peer_node: u32,
    peer_port: u32,
    path: [u8; MAX_PATH],
    path_len: usize,
    file_size: usize,
    base_offset: usize,
    read_limit: usize,
    blksize: usize,
    wsize: usize,
    next_block: usize,
    last_sent_block: usize,
    sent_eof: bool,
}

impl Session {
    const EMPTY: Self = Self {
        active: false,
        is_write_sink: false,
        local_port: 0,
        peer_node: 0,
        peer_port: 0,
        path: [0; MAX_PATH],
        path_len: 0,
        file_size: 0,
        base_offset: 0,
        read_limit: 0,
        blksize: DEFAULT_BLKSIZE,
        wsize: 1,
        next_block: 1,
        last_sent_block: 0,
        sent_eof: false,
    };

    fn path_str(&self) -> &str { core::str::from_utf8(&self.path[..self.path_len]).unwrap_or("") }
}

/// Event describing what `TftpServer` did with an incoming packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Started { local_port: u32 },
    Continued,
    Completed,
    Refused(u16),
    Ignored,
}

/// TFTP-over-QRTR server supporting multiple concurrent read-only transfers on ephemeral local ports.
pub struct TftpServer {
    local_prefix: &'static str,
    max_blksize: usize,
    max_window: usize,
    sessions: [Session; MAX_SESSIONS],
}

impl TftpServer {
    pub const fn new(local_prefix: &'static str, max_blksize: usize) -> Self {
        Self {
            local_prefix,
            max_blksize: if max_blksize < DEFAULT_BLKSIZE { DEFAULT_BLKSIZE } else if max_blksize > MAX_BLKSIZE { MAX_BLKSIZE } else { max_blksize },
            max_window: MAX_WSIZE,
            sessions: [Session::EMPTY; MAX_SESSIONS],
        }
    }

    /// The POCO C40 accepted one block per ACK with the 7680-byte firmware transfer.
    pub const fn jr510(local_prefix: &'static str) -> Self {
        Self { max_window: 1, ..Self::new(local_prefix, 8192) }
    }

    pub fn has_session(&self, local_port: u32) -> bool {
        self.sessions.iter().any(|s| s.active && s.local_port == local_port)
    }

    /// Handles a packet sent to the listening TFTP port (4096):
    /// - `RRQ` for `/readonly/vendor/firmware_mnt/image/<name>` or `/readonly/firmware/image/<name>` reads from `store`;
    /// - `WRQ` for `/readwrite/<name>` (e.g. modem `server_check.txt` probe) is accepted into a RAM-only discard sink;
    /// - all other paths/operations are refused with `ERR_ACCESS_VIOLATION` / `ERR_ILLEGAL_OP`.
    pub fn handle_listen<S, A, F>(
        &mut self,
        store: &mut S,
        listen_port: u32,
        peer_node: u32,
        peer_port: u32,
        pkt: &[u8],
        tx_buf: &mut [u8],
        mut alloc_port: A,
        mut tx: F,
    ) -> Outcome
    where
        S: FileStore,
        A: FnMut() -> u32,
        F: FnMut(u32, u32, u32, &[u8]),
    {
        if tx_buf.len() < 12 { return Outcome::Refused(ERR_BAD_OPTIONS); }
        if pkt.len() < 2 {
            let n = encode_error(ERR_ILLEGAL_OP, "short packet", tx_buf);
            tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
            return Outcome::Refused(ERR_ILLEGAL_OP);
        }
        let op = u16::from_be_bytes([pkt[0], pkt[1]]);
        if op != OP_RRQ && op != OP_WRQ {
            let n = encode_error(ERR_ILLEGAL_OP, "expected RRQ/WRQ", tx_buf);
            tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
            return Outcome::Refused(ERR_ILLEGAL_OP);
        }
        let is_wrq = op == OP_WRQ;

        let mut parts = NulFields::new(&pkt[2..]);
        let Some(req_path) = parts.next_str() else {
            let n = encode_error(ERR_ILLEGAL_OP, "missing filename", tx_buf);
            tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
            return Outcome::Refused(ERR_ILLEGAL_OP);
        };
        let Some(mode) = parts.next_str() else {
            let n = encode_error(ERR_ILLEGAL_OP, "missing mode", tx_buf);
            tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
            return Outcome::Refused(ERR_ILLEGAL_OP);
        };
        if !mode.eq_ignore_ascii_case("octet") {
            let n = encode_error(ERR_ILLEGAL_OP, "octet mode only", tx_buf);
            tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
            return Outcome::Refused(ERR_ILLEGAL_OP);
        }

        let mut mapped_buf = [0u8; MAX_PATH];
        let (mapped_len, file_size) = if is_wrq {
            if !is_readwrite_sink_path(req_path) {
                let n = encode_error(ERR_ACCESS_VIOLATION, "read-only path", tx_buf);
                tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
                return Outcome::Refused(ERR_ACCESS_VIOLATION);
            }
            (0usize, 0usize)
        } else {
            let Some(mapped) = map_readonly_firmware_path(req_path, self.local_prefix, &mut mapped_buf) else {
                let n = encode_error(ERR_ACCESS_VIOLATION, "path refused", tx_buf);
                tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
                return Outcome::Refused(ERR_ACCESS_VIOLATION);
            };
            let len = mapped.len();
            let Some(sz) = store.size(mapped) else {
                let n = encode_error(ERR_NOT_FOUND, "file not found", tx_buf);
                tx(listen_port, peer_node, peer_port, &tx_buf[..n]);
                return Outcome::Refused(ERR_NOT_FOUND);
            };
            (len, sz)
        };

        // Parse RFC 2347 + Qualcomm options.
        let mut blksize = DEFAULT_BLKSIZE;
        let mut wsize = 1usize;
        let mut seek = 0usize;
        let mut rsize: Option<usize> = None;
        let mut want_tsize = false;
        let mut want_blksize = false;
        let mut want_wsize = false;
        let mut want_seek = false;
        let mut want_rsize = false;
        let mut timeoutms: Option<usize> = None;

        while let (Some(k), Some(v)) = (parts.next_str(), parts.next_str()) {
            if k.eq_ignore_ascii_case("blksize") {
                let Some(val) = parse_usize(v) else { return refuse(listen_port, peer_node, peer_port, ERR_BAD_OPTIONS, "bad blksize", tx_buf, &mut tx); };
                blksize = val.clamp(8, self.max_blksize);
                want_blksize = true;
            } else if k.eq_ignore_ascii_case("wsize") {
                let Some(val) = parse_usize(v) else { return refuse(listen_port, peer_node, peer_port, ERR_BAD_OPTIONS, "bad wsize", tx_buf, &mut tx); };
                wsize = val.clamp(1, self.max_window);
                want_wsize = true;
            } else if k.eq_ignore_ascii_case("seek") {
                let Some(val) = parse_usize(v) else { return refuse(listen_port, peer_node, peer_port, ERR_BAD_OPTIONS, "bad seek", tx_buf, &mut tx); };
                seek = val;
                want_seek = true;
            } else if k.eq_ignore_ascii_case("rsize") {
                let Some(val) = parse_usize(v) else { return refuse(listen_port, peer_node, peer_port, ERR_BAD_OPTIONS, "bad rsize", tx_buf, &mut tx); };
                rsize = Some(val);
                want_rsize = true;
            } else if k.eq_ignore_ascii_case("tsize") {
                want_tsize = true;
            } else if k.eq_ignore_ascii_case("timeoutms") {
                if let Some(val) = parse_usize(v) { timeoutms = Some(val); }
            }
        }

        let read_limit = if is_wrq {
            0
        } else {
            if seek > file_size {
                return refuse(listen_port, peer_node, peer_port, ERR_BAD_OPTIONS, "seek past eof", tx_buf, &mut tx);
            }
            let avail = file_size - seek;
            match rsize { Some(r) if r != 0 => r.min(avail), _ => avail }
        };
        let max_fit = tx_buf.len().saturating_sub(4);
        if !is_wrq && blksize > max_fit { blksize = max_fit.max(8); }

        let Some(slot) = self.sessions.iter().position(|s| !s.active) else {
            return refuse(listen_port, peer_node, peer_port, ERR_ACCESS_VIOLATION, "busy", tx_buf, &mut tx);
        };
        let xfer_port = alloc_port();
        let mut sess = Session::EMPTY;
        sess.active = true;
        sess.is_write_sink = is_wrq;
        sess.local_port = xfer_port;
        sess.peer_node = peer_node;
        sess.peer_port = peer_port;
        sess.path[..mapped_len].copy_from_slice(&mapped_buf[..mapped_len]);
        sess.path_len = mapped_len;
        sess.file_size = file_size;
        sess.base_offset = seek;
        sess.read_limit = read_limit;
        sess.blksize = blksize;
        sess.wsize = wsize;
        sess.next_block = 1;
        sess.sent_eof = false;
        self.sessions[slot] = sess;

        let any_opt = want_blksize || want_tsize || want_wsize || want_seek || want_rsize || timeoutms.is_some();
        if any_opt {
            let mut oack = OackWriter::new(tx_buf);
            if want_blksize { oack.opt("blksize", blksize); }
            if want_tsize && !is_wrq { oack.opt("tsize", read_limit); }
            if want_rsize && !is_wrq { oack.opt("rsize", read_limit); }
            if want_seek && !is_wrq { oack.opt("seek", seek); }
            if want_wsize { oack.opt("wsize", wsize); }
            if let Some(t) = timeoutms { oack.opt("timeoutms", t); }
            let n = oack.finish();
            tx(xfer_port, peer_node, peer_port, &tx_buf[..n]);
        } else if is_wrq {
            let mut ack0 = [0u8; 4];
            ack0[0..2].copy_from_slice(&OP_ACK.to_be_bytes());
            ack0[2..4].copy_from_slice(&0u16.to_be_bytes());
            tx(xfer_port, peer_node, peer_port, &ack0);
        } else {
            if let Err(code) = self.send_window(slot, store, tx_buf, &mut tx) {
                return Outcome::Refused(code);
            }
        }
        Outcome::Started { local_port: xfer_port }
    }

    /// Handles a packet arriving on an active transfer's ephemeral local port (`ACK` or `ERROR`).
    pub fn handle_session<S, F>(
        &mut self,
        store: &mut S,
        local_port: u32,
        peer_node: u32,
        peer_port: u32,
        pkt: &[u8],
        tx_buf: &mut [u8],
        mut tx: F,
    ) -> Outcome
    where
        S: FileStore,
        F: FnMut(u32, u32, u32, &[u8]),
    {
        let Some(slot) = self.sessions.iter().position(|s| {
            s.active && s.local_port == local_port && s.peer_node == peer_node && s.peer_port == peer_port
        }) else {
            return Outcome::Ignored;
        };
        if pkt.len() < 4 { return Outcome::Ignored; }
        let op = u16::from_be_bytes([pkt[0], pkt[1]]);
        let code = u16::from_be_bytes([pkt[2], pkt[3]]);
        match op {
            OP_DATA if self.sessions[slot].is_write_sink => {
                // RAM-only write sink: discard payload, ACK block, close on final short block (< blksize).
                let payload_len = pkt.len() - 4;
                let mut ack = [0u8; 4];
                ack[0..2].copy_from_slice(&OP_ACK.to_be_bytes());
                ack[2..4].copy_from_slice(&code.to_be_bytes());
                tx(self.sessions[slot].local_port, peer_node, peer_port, &ack);
                if payload_len < self.sessions[slot].blksize {
                    self.sessions[slot] = Session::EMPTY;
                    Outcome::Completed
                } else {
                    Outcome::Continued
                }
            }
            OP_ACK if !self.sessions[slot].is_write_sink => {
                if pkt.len() != 4 { return Outcome::Ignored; }
                // ACK(0) confirms OACK before any DATA was sent; ACK(last_sent) advances to next window or finishes.
                if self.sessions[slot].sent_eof && code == (self.sessions[slot].last_sent_block as u16) {
                    self.sessions[slot] = Session::EMPTY;
                    return Outcome::Completed;
                }
                if self.sessions[slot].last_sent_block == 0 && code == 0 {
                    self.sessions[slot].next_block = 1;
                } else if code != (self.sessions[slot].last_sent_block as u16) {
                    // Retransmit starting after the acknowledged block (within the current 16-bit window).
                    let delta = (self.sessions[slot].last_sent_block as u16).wrapping_sub(code) as usize;
                    if delta > self.sessions[slot].wsize || delta > self.sessions[slot].last_sent_block {
                        return Outcome::Ignored;
                    }
                    self.sessions[slot].next_block = self.sessions[slot].last_sent_block - delta + 1;
                    self.sessions[slot].sent_eof = false;
                }
                match self.send_window(slot, store, tx_buf, &mut tx) {
                    Ok(()) => Outcome::Continued,
                    Err(code) => Outcome::Refused(code),
                }
            }
            OP_ERROR => {
                self.sessions[slot] = Session::EMPTY;
                if code == ERR_END_OF_TRANSFER { Outcome::Completed } else { Outcome::Refused(code) }
            }
            _ => Outcome::Ignored,
        }
    }

    fn send_window<S, F>(&mut self, slot: usize, store: &mut S, tx_buf: &mut [u8], tx: &mut F) -> Result<(), u16>
    where
        S: FileStore,
        F: FnMut(u32, u32, u32, &[u8]),
    {
        let sess = &mut self.sessions[slot];
        for _ in 0..sess.wsize {
            let blk = sess.next_block;
            let rel_off = blk.saturating_sub(1).saturating_mul(sess.blksize);
            if rel_off > sess.read_limit {
                sess.sent_eof = true;
                break;
            }
            let remain = sess.read_limit - rel_off;
            let want = remain.min(sess.blksize);
            if tx_buf.len() < 4 + want {
                sess.active = false;
                return Err(ERR_BAD_OPTIONS);
            }
            tx_buf[0..2].copy_from_slice(&OP_DATA.to_be_bytes());
            tx_buf[2..4].copy_from_slice(&(blk as u16).to_be_bytes());
            let got = if want > 0 {
                if store.read_at(sess.path_str(), sess.base_offset + rel_off, &mut tx_buf[4..4 + want]) != Some(want) {
                    sess.active = false;
                    refuse(sess.local_port, sess.peer_node, sess.peer_port, ERR_NOT_FOUND, "read failed", tx_buf, tx);
                    return Err(ERR_NOT_FOUND);
                }
                want
            } else {
                0
            };
            tx(sess.local_port, sess.peer_node, sess.peer_port, &tx_buf[..4 + got]);
            sess.last_sent_block = blk;
            sess.next_block = blk + 1;
            if got < sess.blksize {
                sess.sent_eof = true;
                break;
            }
        }
        Ok(())
    }
}

fn refuse<F: FnMut(u32, u32, u32, &[u8])>(
    local_port: u32,
    peer_node: u32,
    peer_port: u32,
    code: u16,
    msg: &str,
    tx_buf: &mut [u8],
    tx: &mut F,
) -> Outcome {
    let n = encode_error(code, msg, tx_buf);
    tx(local_port, peer_node, peer_port, &tx_buf[..n]);
    Outcome::Refused(code)
}

pub fn encode_error(code: u16, msg: &str, out: &mut [u8]) -> usize {
    if out.len() < 5 { return 0; }
    let m = msg.as_bytes();
    let take = m.len().min(out.len().saturating_sub(5));
    out[0..2].copy_from_slice(&OP_ERROR.to_be_bytes());
    out[2..4].copy_from_slice(&code.to_be_bytes());
    out[4..4 + take].copy_from_slice(&m[..take]);
    out[4 + take] = 0;
    5 + take
}

struct NulFields<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> NulFields<'a> {
    fn new(data: &'a [u8]) -> Self { Self { data, pos: 0 } }
    fn next_str(&mut self) -> Option<&'a str> {
        if self.pos >= self.data.len() { return None; }
        let nul = self.data[self.pos..].iter().position(|&b| b == 0)?;
        let s = core::str::from_utf8(&self.data[self.pos..self.pos + nul]).ok()?;
        self.pos += nul + 1;
        Some(s)
    }
}

fn parse_usize(s: &str) -> Option<usize> {
    if s.is_empty() { return None; }
    let mut acc = 0usize;
    for b in s.bytes() {
        if !b.is_ascii_digit() { return None; }
        acc = acc.checked_mul(10)?.checked_add((b - b'0') as usize)?;
    }
    Some(acc)
}

struct OackWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}
impl<'a> OackWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        buf[0..2].copy_from_slice(&OP_OACK.to_be_bytes());
        Self { buf, pos: 2 }
    }
    fn cstr(&mut self, s: &[u8]) {
        if self.pos + s.len() + 1 <= self.buf.len() {
            self.buf[self.pos..self.pos + s.len()].copy_from_slice(s);
            self.buf[self.pos + s.len()] = 0;
            self.pos += s.len() + 1;
        }
    }
    fn opt(&mut self, key: &str, val: usize) {
        self.cstr(key.as_bytes());
        let mut tmp = [0u8; 20];
        let mut n = val;
        let mut i = tmp.len();
        if n == 0 {
            i -= 1;
            tmp[i] = b'0';
        } else {
            while n > 0 {
                i -= 1;
                tmp[i] = b'0' + (n % 10) as u8;
                n /= 10;
            }
        }
        self.cstr(&tmp[i..]);
    }
    fn finish(self) -> usize { self.pos }
}
