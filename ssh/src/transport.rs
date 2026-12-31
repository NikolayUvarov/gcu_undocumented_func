//! The transport (RFC 4253): the version exchange, packets, and the key exchange, curve25519-sha256 (RFC 8731) with an
//! ssh-ed25519 host key (RFC 8709) that must match the caller's pin, then chacha20-poly1305@openssh.com both ways. The
//! client asks for OpenSSH's strict key exchange (kex-strict-c-v00@openssh.com, against CVE-2023-48795): with a server
//! that offers it, nothing but the key exchange's own messages may come before NEWKEYS, and both sequence numbers start
//! again from 0 after it and after every later one.
//!
//! Later exchanges (265-NET-0112): either side may start one with KEXINIT, and the other answers it. This side starts
//! one past REKEY_BYTES either way or REKEY_MS. From its KEXINIT to its NEWKEYS a side sends nothing but the exchange:
//! what else is sent meanwhile waits, at most HELD_MAX of it. The host key must stay the one of the first exchange, and
//! the old keys are wiped as the new ones take over.
use crate::cipher::{ChaChaPoly, TAG};
use crate::wire::{has, Reader, Writer};
use crate::{Error, Io};
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use sha2::{Digest, Sha256};

pub const VERSION: &[u8] = b"SSH-2.0-MIND_Core";
/// The largest packet taken, as RFC 4253 section 6.1 asks every implementation to take.
pub const PACKET_MAX: usize = 35000;
const LINE_MAX: usize = 255;
/// Bytes either way after which a side exchanges keys again, as OpenSSH does with chacha20-poly1305 (265-NET-0112).
pub const REKEY_BYTES: u64 = 1 << 30;
/// And the time after which it does, in milliseconds.
pub const REKEY_MS: u64 = 3600 * 1000;
/// Payloads held while this side's key exchange runs: past it, `send` answers `Again` (MC-5.2).
pub const HELD_MAX: usize = 64 * 1024;
/// The client's packets the server holds while its own exchange waits for the client's KEXINIT: the window it gave
/// and some.
const INBOX_MAX: usize = 4 * 1024 * 1024;

pub const DISCONNECT: u8 = 1;
pub const IGNORE: u8 = 2;
pub const UNIMPLEMENTED: u8 = 3;
pub const DEBUG: u8 = 4;
pub const KEXINIT: u8 = 20;
pub const NEWKEYS: u8 = 21;
pub const KEX_ECDH_INIT: u8 = 30;
pub const KEX_ECDH_REPLY: u8 = 31;
pub const GLOBAL_REQUEST: u8 = 80;
pub const REQUEST_FAILURE: u8 = 82;

const KEX: &[u8] = b"curve25519-sha256";
const KEX_LIBSSH: &[u8] = b"curve25519-sha256@libssh.org";
const STRICT_C: &[u8] = b"kex-strict-c-v00@openssh.com";
const STRICT_S: &[u8] = b"kex-strict-s-v00@openssh.com";
const HOST_KEY: &[u8] = b"ssh-ed25519";
const CIPHER: &[u8] = b"chacha20-poly1305@openssh.com";
// Not used with an AEAD cipher, but the lists must still agree on one.
const MAC: &[u8] = b"hmac-sha2-256";
const NONE: &[u8] = b"none";

pub struct Transport<I: Io> {
    io: I,
    // Received bytes not yet taken as a packet.
    input: Vec<u8>,
    seq_out: u32,
    seq_in: u32,
    sealing: Option<ChaChaPoly>,
    opening: Option<ChaChaPoly>,
    pub session_id: [u8; 32],
    /// The SHA-256 of the server's host key blob.
    pub host_key: [u8; 32],
    // After the first exchange: the client's and the server's version lines, and whether it was strict.
    v_c: Vec<u8>,
    v_s: Vec<u8>,
    strict: bool,
    serving: bool,
    rekey: Option<Rekey>,
    // What this side sends while its exchange runs, and the server's packets taken meanwhile.
    held: Vec<Vec<u8>>,
    held_bytes: usize,
    inbox: VecDeque<Vec<u8>>,
    inbox_bytes: usize,
    // Bytes each way since the keys were made, and when they were.
    sent: u64,
    received: u64,
    since: u64,
    limit: u64,
    clock: Option<fn() -> u64>,
    /// Key exchanges done after the first.
    pub exchanges: u32,
}

// A key exchange after the first: our KEXINIT, the peer's, the client's ephemeral key, and the peer's new keys,
// taken with its NEWKEYS once ours is sent.
struct Rekey { ours: Vec<u8>, theirs: Option<Vec<u8>>, secret: Option<x25519_dalek::StaticSecret>, q_c: [u8; 32], opening: Option<ChaChaPoly>, keyed: bool }

impl<I: Io> Transport<I> {
    fn fill(&mut self, at_least: usize) -> Result<(), Error> {
        let mut buffer = [0u8; 4096];
        while self.input.len() < at_least {
            let n = self.io.receive(&mut buffer)?;
            if n == 0 { return Err(Error::Closed); }
            self.input.extend_from_slice(&buffer[..n]);
        }
        Ok(())
    }

    // The server's identification line, the lines before it skipped (RFC 4253 section 4.2).
    fn version(&mut self) -> Result<Vec<u8>, Error> {
        for _ in 0..32 {
            let line = loop {
                if let Some(end) = self.input.iter().position(|&b| b == b'\n') {
                    let line: Vec<u8> = self.input.drain(..=end).collect();
                    break line;
                }
                if self.input.len() > LINE_MAX { return Err(Error::Protocol); }
                let have = self.input.len();
                self.fill(have + 1)?;
            };
            let line = line.strip_suffix(b"\n").unwrap_or(&line);
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.starts_with(b"SSH-2.0-") { return Ok(line.to_vec()); }
            if line.starts_with(b"SSH-") { return Err(Error::Algorithms); }
        }
        Err(Error::Protocol)
    }

    /// Sends one packet, or holds it while this side's key exchange runs and it is not part of it (RFC 4253 section
    /// 7.1): `Again` when HELD_MAX are held.
    pub fn send(&mut self, payload: &[u8], random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        if self.paused() && !matches!(payload.first(), Some(1..=4) | Some(20..=49)) {
            if self.held_bytes + payload.len() > HELD_MAX { return Err(Error::Again); }
            self.held_bytes += payload.len();
            self.held.push(payload.to_vec());
            return Ok(());
        }
        self.seal(payload, random)
    }

    // One packet: padded to a multiple of 8 (without the length field once encrypted), padding random.
    fn seal(&mut self, payload: &[u8], random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        let sealed = self.sealing.is_some();
        let unpadded = 1 + payload.len() + if sealed { 0 } else { 4 };
        let mut pad = 8 - unpadded % 8;
        if pad < 4 { pad += 8; }
        let length = 1 + payload.len() + pad;
        let mut packet = Vec::with_capacity(4 + length + TAG);
        packet.extend_from_slice(&(length as u32).to_be_bytes());
        packet.push(pad as u8);
        packet.extend_from_slice(payload);
        let mut padding = [0u8; 16];
        if !random(&mut padding[..pad]) { return Err(Error::Random); }
        packet.extend_from_slice(&padding[..pad]);
        if let Some(cipher) = &self.sealing {
            let tag = cipher.seal(self.seq_out, &mut packet);
            packet.extend_from_slice(&tag);
        }
        self.seq_out = self.seq_out.wrapping_add(1);
        self.sent += packet.len() as u64;
        self.io.send(&packet)
    }

    /// The next packet's payload.
    pub fn receive(&mut self) -> Result<Vec<u8>, Error> {
        self.fill(4)?;
        let length = match &self.opening { Some(cipher) => cipher.length(self.seq_in, &self.input[..4]), None => u32::from_be_bytes([self.input[0], self.input[1], self.input[2], self.input[3]]) } as usize;
        if !(5..=PACKET_MAX).contains(&length) || (self.opening.is_some() && length % 8 != 0) { return Err(Error::Protocol); }
        let tag = if self.opening.is_some() { TAG } else { 0 };
        self.fill(4 + length + tag)?;
        let mut packet: Vec<u8> = self.input.drain(..4 + length + tag).collect();
        if let Some(cipher) = &self.opening {
            let (body, mac) = packet.split_at_mut(4 + length);
            cipher.open(self.seq_in, body, mac)?;
        }
        self.seq_in = self.seq_in.wrapping_add(1);
        self.received += packet.len() as u64;
        let pad = packet[4] as usize;
        if pad < 4 || pad + 1 >= length { return Err(Error::Protocol); }
        Ok(packet[5..4 + length - pad].to_vec())
    }

    /// The next packet that is not transport chatter: IGNORE, DEBUG and UNIMPLEMENTED are skipped, a global request
    /// that wants a reply is refused, DISCONNECT ends the session, and a key exchange after the first is taken here, in
    /// the client's role.
    pub fn next(&mut self, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<Vec<u8>, Error> { self.advance(random, None) }

    fn advance(&mut self, random: &mut dyn FnMut(&mut [u8]) -> bool, mut host: Option<&mut dyn crate::Keys>) -> Result<Vec<u8>, Error> {
        loop {
            if self.rekey.is_none() {
                if let Some(p) = self.inbox.pop_front() { self.inbox_bytes -= p.len(); return Ok(p); }
                if self.due() { self.begin(random)?; }
            }
            let payload = self.receive()?;
            match payload.first() {
                Some(&IGNORE) | Some(&DEBUG) | Some(&UNIMPLEMENTED) => continue,
                Some(&DISCONNECT) => return Err(Error::Disconnected),
                Some(&GLOBAL_REQUEST) => {
                    let mut r = Reader::new(&payload[1..]);
                    let _name = r.string()?;
                    if r.bool()? { self.send(&[REQUEST_FAILURE], random).map_err(|e| if e == Error::Again { Error::Protocol } else { e })?; }
                    continue;
                }
                Some(&KEXINIT) => self.their_kexinit(payload, random)?,
                Some(&KEX_ECDH_INIT) if self.serving => self.ecdh_init(&payload, host.as_deref_mut().ok_or(Error::NoKey)?, random)?,
                Some(&KEX_ECDH_REPLY) if !self.serving => self.ecdh_reply(&payload, random)?,
                Some(&NEWKEYS) => self.newkeys()?,
                Some(20..=49) => return Err(Error::Protocol),
                Some(_) => {
                    // The peer sends nothing but the exchange from its KEXINIT to its NEWKEYS.
                    if self.rekey.as_ref().is_some_and(|k| k.theirs.is_some()) { return Err(Error::Protocol); }
                    // The server takes nothing else while its own exchange runs: it holds the client's packets.
                    if self.serving && self.rekey.is_some() {
                        self.inbox_bytes += payload.len();
                        if self.inbox_bytes > INBOX_MAX { return Err(Error::Protocol); }
                        self.inbox.push_back(payload);
                        continue;
                    }
                    return Ok(payload);
                }
                None => return Err(Error::Protocol),
            }
        }
    }

    /// A connection's transport before its key exchange: nothing sent yet.
    pub fn new(io: I) -> Self {
        Transport {
            io, input: Vec::new(), seq_out: 0, seq_in: 0, sealing: None, opening: None, session_id: [0; 32], host_key: [0; 32],
            v_c: Vec::new(), v_s: Vec::new(), strict: false, serving: false, rekey: None, held: Vec::new(), held_bytes: 0,
            inbox: VecDeque::new(), inbox_bytes: 0, sent: 0, received: 0, since: 0, limit: REKEY_BYTES, clock: None, exchanges: 0,
        }
    }

    /// The connection's bytes (the stepped client's pipe, 265-NET-0111).
    pub fn io(&mut self) -> &mut I { &mut self.io }

    /// Received bytes held for the next packet.
    pub fn held(&self) -> usize { self.input.len() }

    /// Milliseconds from any fixed point, for REKEY_MS; without it only the bytes start an exchange.
    pub fn clock(&mut self, now: fn() -> u64) { self.clock = Some(now); self.since = now(); }

    /// The bytes either way after which this side exchanges keys again (REKEY_BYTES; lower for a test).
    pub fn rekey_limit(&mut self, bytes: u64) { self.limit = bytes.max(1); }

    /// Whether this side's key exchange runs and holds what else it sends.
    pub fn paused(&self) -> bool { self.rekey.as_ref().is_some_and(|k| !k.keyed) }

    fn now(&self) -> u64 { self.clock.map_or(0, |now| now()) }

    // Keys in use, no exchange running, and past a bound.
    fn due(&self) -> bool {
        self.sealing.is_some() && self.rekey.is_none()
            && (self.sent >= self.limit || self.received >= self.limit || self.clock.is_some_and(|now| now().saturating_sub(self.since) >= REKEY_MS))
    }

    // This side's KEXINIT of an exchange after the first.
    fn begin(&mut self, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        let ours = kexinit(None, random)?;
        self.seal(&ours, random)?;
        self.rekey = Some(Rekey { ours, theirs: None, secret: None, q_c: [0; 32], opening: None, keyed: false });
        Ok(())
    }

    // The peer's KEXINIT after the first exchange, answered with ours if it starts one; the client's ECDH_INIT then.
    fn their_kexinit(&mut self, theirs: Vec<u8>, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        if self.sealing.is_none() || self.rekey.as_ref().is_some_and(|k| k.theirs.is_some()) { return Err(Error::Protocol); }
        offer(&theirs, b"")?;
        if self.rekey.is_none() { self.begin(random)?; }
        let mut q_c = [0u8; 32];
        let secret = if self.serving { None } else {
            let secret = ephemeral(random)?;
            q_c = *x25519_dalek::PublicKey::from(&secret).as_bytes();
            let mut init = Writer::new(KEX_ECDH_INIT);
            init.string(&q_c);
            self.seal(&init.data, random)?;
            Some(secret)
        };
        let k = self.rekey.as_mut().ok_or(Error::Protocol)?;
        (k.theirs, k.secret, k.q_c) = (Some(theirs), secret, q_c);
        Ok(())
    }

    // The new keys made: ours sent with NEWKEYS and used from it on, and what was held sent with them.
    fn keyed(&mut self, k: &[u8], h: &[u8; 32], random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        let (ours, theirs) = if self.serving { (b'D', b'C') } else { (b'C', b'D') };
        self.seal(&[NEWKEYS], random)?;
        self.sealing = Some(ChaChaPoly::new(&derive(k, h, ours, &self.session_id)));
        if self.strict { self.seq_out = 0; }
        let opening = ChaChaPoly::new(&derive(k, h, theirs, &self.session_id));
        let r = self.rekey.as_mut().ok_or(Error::Protocol)?;
        (r.opening, r.keyed) = (Some(opening), true);
        for payload in core::mem::take(&mut self.held) { self.seal(&payload, random)?; }
        self.held_bytes = 0;
        Ok(())
    }

    // The client's ECDH_REPLY of a later exchange: the host key of the first, its signature of the new exchange hash.
    fn ecdh_reply(&mut self, reply: &[u8], random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        let r = self.rekey.as_mut().ok_or(Error::Protocol)?;
        let secret = r.secret.take().ok_or(Error::Protocol)?;
        let (q_c, i_c, i_s) = (r.q_c, r.ours.clone(), r.theirs.clone().ok_or(Error::Protocol)?);
        let mut m = Reader::new(&reply[1..]);
        let (k_s, q_s, signature) = (m.string()?, m.string()?, m.string()?);
        if <[u8; 32]>::from(Sha256::digest(k_s)) != self.host_key { return Err(Error::HostKey); }
        let q_s: [u8; 32] = q_s.try_into().map_err(|_| Error::Protocol)?;
        let mut k = shared(secret, q_s)?;
        let h = hash(&self.v_c, &self.v_s, &i_c, &i_s, k_s, &q_c, &q_s, &k.data);
        verify(k_s, signature, &h)?;
        let done = self.keyed(&k.data, &h, random);
        k.data.fill(0);
        done
    }

    // The new NEWKEYS of the peer: its keys from the next packet on; the exchange done.
    fn newkeys(&mut self) -> Result<(), Error> {
        let opening = self.rekey.as_mut().and_then(|k| k.opening.take()).ok_or(Error::Protocol)?;
        self.opening = Some(opening);
        if self.strict { self.seq_in = 0; }
        self.rekey = None;
        (self.sent, self.received, self.since) = (0, 0, self.now());
        self.exchanges += 1;
        Ok(())
    }
}

// A KEXINIT, its cookie random; `marker` names strict key exchange in the first.
fn kexinit(marker: Option<&[u8]>, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<Vec<u8>, Error> {
    let mut cookie = [0u8; 16];
    if !random(&mut cookie) { return Err(Error::Random); }
    let mut kexinit = Writer::new(KEXINIT);
    kexinit.raw(&cookie);
    let mut kex = Vec::from(KEX);
    kex.extend_from_slice(b",");
    kex.extend_from_slice(KEX_LIBSSH);
    if let Some(marker) = marker { kex.extend_from_slice(b","); kex.extend_from_slice(marker); }
    for list in [&kex[..], HOST_KEY, CIPHER, CIPHER, MAC, MAC, NONE, NONE, b"", b""] { kexinit.string(list); }
    kexinit.bool(false).u32(0);
    Ok(kexinit.data)
}

// The peer's KEXINIT: each list must hold this side's one algorithm (RFC 4253 section 7.1), and no guessed packet
// follows it. Whether its key exchange list names `marker`.
fn offer(theirs: &[u8], marker: &[u8]) -> Result<bool, Error> {
    if theirs.first() != Some(&KEXINIT) || theirs.len() < 17 { return Err(Error::Protocol); }
    let mut r = Reader::new(&theirs[17..]);
    let lists: [&[u8]; 8] = [r.string()?, r.string()?, r.string()?, r.string()?, r.string()?, r.string()?, r.string()?, r.string()?];
    if !(has(lists[0], KEX) || has(lists[0], KEX_LIBSSH)) || !has(lists[1], HOST_KEY) || !has(lists[2], CIPHER) || !has(lists[3], CIPHER)
        || !has(lists[4], MAC) || !has(lists[5], MAC) || !has(lists[6], NONE) || !has(lists[7], NONE) { return Err(Error::Algorithms); }
    let _ = (r.string()?, r.string()?);
    if r.bool()? { return Err(Error::Algorithms); }
    Ok(!marker.is_empty() && has(lists[0], marker))
}

fn ephemeral(random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<x25519_dalek::StaticSecret, Error> {
    let mut seed = [0u8; 32];
    if !random(&mut seed) { return Err(Error::Random); }
    let secret = x25519_dalek::StaticSecret::from(seed);
    seed.fill(0);
    Ok(secret)
}

// K, the shared secret as an mpint; wiped by the caller.
fn shared(secret: x25519_dalek::StaticSecret, q: [u8; 32]) -> Result<Writer, Error> {
    let shared = secret.diffie_hellman(&x25519_dalek::PublicKey::from(q));
    if !shared.was_contributory() { return Err(Error::Protocol); }
    let mut k = Writer::default();
    k.mpint(shared.as_bytes());
    Ok(k)
}

// The exchange hash H (RFC 8731 section 3.1).
#[allow(clippy::too_many_arguments)]
fn hash(v_c: &[u8], v_s: &[u8], i_c: &[u8], i_s: &[u8], k_s: &[u8], q_c: &[u8], q_s: &[u8], k: &[u8]) -> [u8; 32] {
    let mut h = Writer::default();
    h.string(v_c).string(v_s).string(i_c).string(i_s).string(k_s).string(q_c).string(q_s).raw(k);
    Sha256::digest(&h.data).into()
}

// The host key's ssh-ed25519 signature of H.
fn verify(k_s: &[u8], signature: &[u8], h: &[u8; 32]) -> Result<(), Error> {
    let mut key = Reader::new(k_s);
    if key.string()? != HOST_KEY { return Err(Error::HostKey); }
    let public: [u8; 32] = key.string()?.try_into().map_err(|_| Error::HostKey)?;
    let mut sig = Reader::new(signature);
    if sig.string()? != HOST_KEY { return Err(Error::Signature); }
    let sig: [u8; 64] = sig.string()?.try_into().map_err(|_| Error::Signature)?;
    let verifying = ed25519_dalek::VerifyingKey::from_bytes(&public).map_err(|_| Error::Signature)?;
    verifying.verify_strict(h, &ed25519_dalek::Signature::from_bytes(&sig)).map_err(|_| Error::Signature)
}

/// The client's key exchange in steps, as the server's packets come (265-NET-0111): curve25519-sha256 with an
/// ssh-ed25519 host key, strict when the server offers it.
pub struct Kex { phase: u8, theirs: Vec<u8>, i_c: Vec<u8>, i_s: Vec<u8>, strict: bool, secret: Option<x25519_dalek::StaticSecret>, q_c: [u8; 32], opening: Option<ChaChaPoly> }

/// Where a key exchange stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kexed {
    /// It waits for the server's bytes.
    Pending,
    /// The server's host key (the SHA-256 of its blob), its signature of the exchange verified; nothing more is done.
    HostKey([u8; 32]),
    /// The keys are in use both ways.
    Done,
}

impl<I: Io> Transport<I> {
    /// Sends the version line and KEXINIT at once, as RFC 4253 section 7.1 lets a side do.
    pub fn start(&mut self, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<Kex, Error> {
        let mut ours = Vec::from(VERSION);
        ours.extend_from_slice(b"\r\n");
        self.io.send(&ours)?;
        let i_c = kexinit(Some(STRICT_C), random)?;
        self.seal(&i_c, random)?;
        Ok(Kex { phase: 0, theirs: Vec::new(), i_c, i_s: Vec::new(), strict: false, secret: None, q_c: [0; 32], opening: None })
    }

    /// Takes the exchange as far as the received bytes allow (`Again` from the I/O: wait for more). With `pin`, a host
    /// key that is not the pinned one ends it before anything is signed or sent; without, it ends at the host key.
    pub fn exchange(&mut self, kex: &mut Kex, pin: Option<&[u8; 32]>, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<Kexed, Error> {
        loop {
            let step = match kex.phase {
                0 => self.version().map(|theirs| { kex.theirs = theirs; }),
                1 => self.receive().and_then(|i_s| self.server_kexinit(kex, i_s, random)),
                2 => match self.receive() {
                    Ok(p) if matches!(p.first(), Some(&IGNORE) | Some(&DEBUG)) && !kex.strict => continue,
                    Ok(p) if p.first() == Some(&KEX_ECDH_REPLY) => match self.reply(kex, &p, pin, random)? { Some(key) => return Ok(Kexed::HostKey(key)), None => Ok(()) },
                    Ok(_) => Err(Error::Protocol),
                    Err(e) => Err(e),
                },
                3 => match self.receive() {
                    Ok(p) if p.first() == Some(&NEWKEYS) => {
                        self.opening = kex.opening.take();
                        if kex.strict { self.seq_in = 0; }
                        (self.v_c, self.v_s, self.strict) = (VERSION.to_vec(), core::mem::take(&mut kex.theirs), kex.strict);
                        (self.sent, self.received, self.since) = (0, 0, self.now());
                        kex.phase = 4;
                        return Ok(Kexed::Done);
                    }
                    Ok(_) => Err(Error::Protocol),
                    Err(e) => Err(e),
                },
                _ => return Ok(Kexed::Done),
            };
            match step {
                Ok(()) => kex.phase += 1,
                Err(Error::Again) => return Ok(Kexed::Pending),
                Err(e) => return Err(e),
            }
        }
    }

    // The server's KEXINIT, its first packet when the exchange is strict; then our ECDH_INIT.
    fn server_kexinit(&mut self, kex: &mut Kex, i_s: Vec<u8>, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        kex.strict = offer(&i_s, STRICT_S)?;
        let secret = ephemeral(random)?;
        kex.q_c = *x25519_dalek::PublicKey::from(&secret).as_bytes();
        let mut init = Writer::new(KEX_ECDH_INIT);
        init.string(&kex.q_c);
        self.seal(&init.data, random)?;
        kex.secret = Some(secret);
        kex.i_s = i_s;
        Ok(())
    }

    // The server's ECDH_REPLY: its host key against the pin, its signature of the exchange hash, then NEWKEYS sent.
    // Some(key) without a pin: the host key alone was asked.
    fn reply(&mut self, kex: &mut Kex, reply: &[u8], pin: Option<&[u8; 32]>, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<Option<[u8; 32]>, Error> {
        let mut r = Reader::new(&reply[1..]);
        let (k_s, q_s, signature) = (r.string()?, r.string()?, r.string()?);
        let host_key: [u8; 32] = Sha256::digest(k_s).into();
        self.host_key = host_key;
        if pin.is_some_and(|pin| host_key != *pin) { return Err(Error::HostKey); }
        let q_s: [u8; 32] = q_s.try_into().map_err(|_| Error::Protocol)?;
        let mut k = shared(kex.secret.take().ok_or(Error::Protocol)?, q_s)?;
        let h = hash(VERSION, &kex.theirs, &kex.i_c, &kex.i_s, k_s, &kex.q_c, &q_s, &k.data);
        if let Err(e) = verify(k_s, signature, &h) { k.data.fill(0); return Err(e); }
        if pin.is_none() { k.data.fill(0); return Ok(Some(host_key)); }
        self.session_id = h;

        self.seal(&[NEWKEYS], random)?;
        self.sealing = Some(ChaChaPoly::new(&derive(&k.data, &h, b'C', &h)));
        if kex.strict { self.seq_out = 0; }
        // The server's keys, taken with its NEWKEYS.
        kex.opening = Some(ChaChaPoly::new(&derive(&k.data, &h, b'D', &h)));
        k.data.fill(0);
        Ok(None)
    }
}

/// The server's first key exchange in steps, as the client's packets come (265-NET-0114).
#[cfg(feature = "server")]
#[derive(Default)]
pub struct Accept { phase: u8, strict: bool, i_c: Vec<u8>, i_s: Vec<u8>, opening: Option<ChaChaPoly> }

#[cfg(feature = "server")]
impl<I: Io> Transport<I> {
    /// The server's side (112-NET-0071), its version line sent at once.
    pub fn serve(io: I) -> Result<(Self, Accept), Error> {
        let mut t = Transport::new(io);
        t.serving = true;
        let mut ours = Vec::from(VERSION);
        ours.extend_from_slice(b"\r\n");
        t.io.send(&ours)?;
        Ok((t, Accept::default()))
    }

    /// Takes the exchange as far as the received bytes allow: curve25519-sha256 with the host key `host` signs for (its
    /// exchange hash, 32 bytes, alone), strict when the client asks for it. The session identifier is the exchange hash;
    /// `host_key` holds the SHA-256 of the host key blob. True: the keys are in use both ways.
    pub fn accept(&mut self, a: &mut Accept, host: &mut dyn crate::Keys, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<bool, Error> {
        loop {
            let packet = match a.phase {
                0 => self.version(),
                1..=3 => self.receive(),
                _ => return Ok(true),
            };
            let p = match packet { Ok(p) => p, Err(Error::Again) => return Ok(false), Err(e) => return Err(e) };
            match (a.phase, p.first()) {
                (0, _) => {
                    (self.v_c, self.v_s) = (p, VERSION.to_vec());
                    a.i_s = kexinit(Some(STRICT_S), random)?;
                    self.seal(&a.i_s, random)?;
                }
                // The client's KEXINIT, its first packet when the exchange is strict.
                (1, _) => { a.strict = offer(&p, STRICT_C)?; a.i_c = p; }
                (_, Some(&IGNORE) | Some(&DEBUG)) if !a.strict => continue,
                (2, Some(&KEX_ECDH_INIT)) => {
                    self.strict = a.strict;
                    let (mut k, h) = self.answer(&p, &a.i_c, &a.i_s, host, random)?;
                    self.session_id = h;
                    let sent = self.seal(&[NEWKEYS], random);
                    self.sealing = Some(ChaChaPoly::new(&derive(&k.data, &h, b'D', &h)));
                    if a.strict { self.seq_out = 0; }
                    // The client's keys, taken with its NEWKEYS.
                    a.opening = Some(ChaChaPoly::new(&derive(&k.data, &h, b'C', &h)));
                    k.data.fill(0);
                    sent?;
                }
                (3, Some(&NEWKEYS)) => {
                    self.opening = a.opening.take();
                    if a.strict { self.seq_in = 0; }
                    (self.sent, self.received, self.since) = (0, 0, self.now());
                }
                _ => return Err(Error::Protocol),
            }
            a.phase += 1;
        }
    }

    /// The next packet, as `next`, in the server's role: a key exchange after the first is signed with `host`.
    pub fn next_serving(&mut self, random: &mut dyn FnMut(&mut [u8]) -> bool, host: &mut dyn crate::Keys) -> Result<Vec<u8>, Error> {
        self.advance(random, Some(host))
    }

    // The client's ECDH_INIT answered: K and H, the ECDH_REPLY with the host key's signature of H sent.
    fn answer(&mut self, init: &[u8], i_c: &[u8], i_s: &[u8], host: &mut dyn crate::Keys, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(Writer, [u8; 32]), Error> {
        let q_c: [u8; 32] = Reader::new(&init[1..]).string()?.try_into().map_err(|_| Error::Protocol)?;
        let secret = ephemeral(random)?;
        let q_s = *x25519_dalek::PublicKey::from(&secret).as_bytes();
        let mut k = shared(secret, q_c)?;
        let k_s = crate::login::key_blob(&host.public());
        let host_key: [u8; 32] = Sha256::digest(&k_s).into();
        // A later exchange keeps the first one's host key.
        if self.sealing.is_some() && host_key != self.host_key { k.data.fill(0); return Err(Error::HostKey); }
        self.host_key = host_key;
        let h = hash(&self.v_c, &self.v_s, i_c, i_s, &k_s, &q_c, &q_s, &k.data);
        let Some(signature) = host.sign(&h) else { k.data.fill(0); return Err(Error::NoKey) };
        let mut blob = Writer::default();
        blob.string(HOST_KEY).string(&signature);
        let mut reply = Writer::new(KEX_ECDH_REPLY);
        reply.string(&k_s).string(&q_s).string(&blob.data);
        if let Err(e) = self.seal(&reply.data, random) { k.data.fill(0); return Err(e); }
        Ok((k, h))
    }

    // The client's ECDH_INIT of a later exchange: answered, then the new keys.
    fn ecdh_init(&mut self, init: &[u8], host: &mut dyn crate::Keys, random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> {
        let r = self.rekey.as_ref().ok_or(Error::Protocol)?;
        if r.keyed { return Err(Error::Protocol); }
        let (i_c, i_s) = (r.theirs.clone().ok_or(Error::Protocol)?, r.ours.clone());
        let (mut k, h) = self.answer(init, &i_c, &i_s, host, random)?;
        let done = self.keyed(&k.data, &h, random);
        k.data.fill(0);
        done
    }
}

#[cfg(not(feature = "server"))]
impl<I: Io> Transport<I> {
    fn ecdh_init(&mut self, _init: &[u8], _host: &mut dyn crate::Keys, _random: &mut dyn FnMut(&mut [u8]) -> bool) -> Result<(), Error> { Err(Error::Protocol) }
}

// The 64 bytes of a direction's key (RFC 4253 section 7.2): HASH(K || H || letter || session_id), then extended.
fn derive(k: &[u8], h: &[u8; 32], letter: u8, session_id: &[u8; 32]) -> [u8; 64] {
    let mut first = Sha256::new();
    first.update(k);
    first.update(h);
    first.update([letter]);
    first.update(session_id);
    let first: [u8; 32] = first.finalize().into();
    let mut second = Sha256::new();
    second.update(k);
    second.update(h);
    second.update(first);
    let second: [u8; 32] = second.finalize().into();
    let mut key = [0u8; 64];
    key[..32].copy_from_slice(&first);
    key[32..].copy_from_slice(&second);
    key
}
