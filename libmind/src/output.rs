//! What a program prints, also sent to the program that started it (issue 162): when its launcher lent an endpoint in
//! `SLOT_CONSOLE` (`console` does), `mind::process::log` sends each piece of output there as well as to the kernel's
//! log, 15 bytes a message — the length in the first byte, then the bytes. Whether the slot holds an endpoint is looked
//! at once, before `main` (a service may later receive capabilities in slot 9). What the launcher does not take in time is
//! counted and said where it is missing (000-LNK-0069), in the output itself: `console` shows that line, `link` keeps it with
//! a run's output. The shell's pipes, redirects and captures read the kernel's copy and never hold it. `pack`, `unpack` and `Lost` make no system calls:
//! tests/console_host.rs.
pub const CHUNK: usize = 15;

/// Output the launcher did not take, and the line that says so in its place, before the next piece it does take.
pub struct Lost(core::sync::atomic::AtomicUsize);
impl Lost {
    pub const fn new() -> Self { Self(core::sync::atomic::AtomicUsize::new(0)) }

    /// `bytes` more were not taken.
    pub fn count(&self, bytes: usize) { if bytes > 0 { self.0.fetch_add(bytes, core::sync::atomic::Ordering::Relaxed); } }

    /// Delivers `bytes` through `deliver`, which says how many bytes it got through; what was lost before is said first.
    pub fn send(&self, bytes: &[u8], mut deliver: impl FnMut(&[u8]) -> usize) {
        let before = self.0.swap(0, core::sync::atomic::Ordering::Relaxed);
        if before > 0 {
            let mut line = [0u8; 64];
            let n = said(before, &mut line);
            if deliver(&line[..n]) < n { self.count(before); self.count(bytes.len()); return; }
        }
        self.count(bytes.len() - deliver(bytes).min(bytes.len()));
    }
}

// "\n[N BYTES OF OUTPUT LOST HERE: NOT TAKEN]\n" into `out`; its length.
fn said(bytes: usize, out: &mut [u8; 64]) -> usize {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut left = bytes;
    loop { at -= 1; digits[at] = b'0' + (left % 10) as u8; left /= 10; if left == 0 { break; } }
    let mut n = 0;
    for part in [b"\n[".as_slice(), &digits[at..], b" BYTES OF OUTPUT LOST HERE: NOT TAKEN"] { out[n..n + part.len()].copy_from_slice(part); n += part.len(); }
    out[n..n + 2].copy_from_slice(b"]\n");
    n + 2
}

/// The message words for up to `CHUNK` bytes.
pub fn pack(bytes: &[u8]) -> [usize; 2] {
    let len = bytes.len().min(CHUNK);
    let mut raw = [0u8; 16];
    raw[0] = len as u8;
    raw[1..1 + len].copy_from_slice(&bytes[..len]);
    [usize::from_le_bytes(raw[..8].try_into().unwrap()), usize::from_le_bytes(raw[8..].try_into().unwrap())]
}

/// The bytes of a message, into `out`; their count.
pub fn unpack(data: [usize; 2], out: &mut [u8; CHUNK]) -> usize {
    let mut raw = [0u8; 16];
    raw[..8].copy_from_slice(&data[0].to_le_bytes());
    raw[8..].copy_from_slice(&data[1].to_le_bytes());
    let len = (raw[0] as usize).min(CHUNK);
    out[..len].copy_from_slice(&raw[1..1 + len]);
    len
}

#[cfg(target_os = "none")]
mod system {
    use crate::abi::{CAP_KIND_ENDPOINT, SLOT_CONSOLE};
    use crate::ipc::{Endpoint, Message};
    use core::sync::atomic::{AtomicBool, Ordering};

    static OPEN: AtomicBool = AtomicBool::new(false);
    static LENT: AtomicBool = AtomicBool::new(false);
    static LOST: super::Lost = super::Lost::new();

    /// Before `main` (`mind::entry!`): whether the launcher lent an endpoint for the output.
    pub fn prepare() {
        let lent = crate::dev::cap_info(SLOT_CONSOLE).0 == CAP_KIND_ENDPOINT;
        OPEN.store(lent, Ordering::Relaxed);
        LENT.store(lent, Ordering::Relaxed);
    }

    /// Whether the launcher lent an endpoint for the output and it is gone: its console ended, so nobody sees what the
    /// program prints (176-KRN-0103). Known at the first output after it went.
    pub fn gone() -> bool { LENT.load(Ordering::Relaxed) && !OPEN.load(Ordering::Relaxed) }

    /// Sends `bytes` to the launcher's endpoint, if there is one. A launcher that does not take a message within half
    /// a second loses the rest of this piece, and is told how much before the next; one that ended gets no more.
    pub fn send(bytes: &[u8]) { if OPEN.load(Ordering::Relaxed) { LOST.send(bytes, deliver); } }

    /// At the program's end: what was lost of its last output is said, if the launcher takes that.
    pub fn finish() { send(&[]); }

    fn deliver(bytes: &[u8]) -> usize {
        let mut sent = 0;
        for chunk in bytes.chunks(super::CHUNK) {
            if !OPEN.load(Ordering::Relaxed) { break; }
            let [a, b] = super::pack(chunk);
            match Endpoint(SLOT_CONSOLE).send_timeout(&Message::new(a, b), 500) {
                Ok(()) => sent += chunk.len(),
                Err(crate::sys::Error::Peer) | Err(crate::sys::Error::Rights) | Err(crate::sys::Error::NotFound) => OPEN.store(false, Ordering::Relaxed),
                Err(_) => break,
            }
        }
        sent
    }
}
#[cfg(target_os = "none")]
pub use system::{finish, gone, prepare, send};
