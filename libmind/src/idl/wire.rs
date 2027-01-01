//! MIND IDL wire format (docs/idl/README.md). Word calls: word 0 = method:8 | major:8 | fields from bit 16, word 1 =
//! fields; a reply has the status in bits 0..8 of word 0 and the result from bit 16. Buffer calls (v0.2): word 0 =
//! method | major << 8 | request length << 16, the client's buffer travels as the memory capability, the reply is
//! status | reply length << 16 and its payload is in the same buffer.
use crate::abi::{CAP_BADGE, CAP_KIND_MEMORY};
use crate::ipc::{self, Endpoint, Message, Received};
use crate::mem::{Mapping, Pages};
use crate::sys::{Error, Result};
use core::cell::Cell;
use core::mem::ManuallyDrop;
use core::sync::atomic::{AtomicUsize, Ordering};
// Rights a capability keeps on the wire: all but the right to badge it (000-KRN-0073).
const PASSED: u8 = !CAP_BADGE;

/// A client's call buffer (000-KRN-0226): its pages overwritten with zeros when it is dropped, on every way out of the
/// call, so that what the call carried, a secret among it, is not left in them. A buffer of one page is then kept for the
/// thread's next call, unless the server may still reach it: to take, zero and free a page anew cost more than the call
/// itself. The others are freed.
pub struct Wiped { pages: ManuallyDrop<Pages>, lent: Cell<bool> }
const KEPT_BYTES: usize = 4096;
static KEPT: [AtomicUsize; crate::abi::THREADS_MAX + 1] = [const { AtomicUsize::new(0) }; crate::abi::THREADS_MAX + 1];
/// The buffer of a call: the page the thread kept from its last one, or new pages.
pub fn buffer(bytes: usize) -> Result<Wiped> {
    let kept = if bytes == KEPT_BYTES { KEPT[crate::sys::thread_index()].swap(0, Ordering::Relaxed) } else { 0 };
    let pages = if kept == 0 { Pages::new(bytes).ok_or(Error::NoMemory)? } else { unsafe { Pages::from_address(kept, bytes) } };
    Ok(Wiped { pages: ManuallyDrop::new(pages), lent: Cell::new(false) })
}
impl core::ops::Deref for Wiped { type Target = Pages; fn deref(&self) -> &Pages { &self.pages } }
impl core::ops::DerefMut for Wiped { fn deref_mut(&mut self) -> &mut Pages { &mut self.pages } }
impl Drop for Wiped {
    // Volatile stores, which the compiler keeps although the pages may be freed next; by words where the buffer is aligned
    // to them, as pages are.
    fn drop(&mut self) {
        let mut pages = unsafe { ManuallyDrop::take(&mut self.pages) };
        let (head, words, tail) = unsafe { pages.as_mut_slice().align_to_mut::<u64>() };
        for word in words { unsafe { core::ptr::write_volatile(word, 0) } }
        for byte in head.iter_mut().chain(tail) { unsafe { core::ptr::write_volatile(byte, 0) } }
        if pages.len() != KEPT_BYTES || self.lent.get() { return; }
        let before = KEPT[crate::sys::thread_index()].swap(pages.into_address(), Ordering::Relaxed);
        if before != 0 { drop(unsafe { Pages::from_address(before, KEPT_BYTES) }); }
    }
}

pub const STATUS_OK: usize = 0;
pub const STATUS_NONE: usize = 1; // option result: none
pub const STATUS_ERROR: usize = 2; // result<_, error-code> or result<_, enum>: the error code or case is in word 1
pub const STATUS_INVALID: usize = 0x80; // the request failed the receiver's schema check
pub const STATUS_VERSION: usize = 0x81; // the receiver serves another major version

/// Why the receiver rejected a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject { Invalid, Version }

pub fn field(words: &[usize; 2], word: usize, shift: u32, bits: u32) -> usize {
    let mask = if bits >= 64 { usize::MAX } else { (1 << bits) - 1 };
    (words[word] >> shift) & mask
}

// How long a word call waits for its reply in ms (0: no limit), set around calls with `with_timeout`: each thread's own,
// so that one's limit neither ends nor lengthens another's call.
static TIMEOUTS: [core::sync::atomic::AtomicU32; crate::abi::THREADS_MAX + 1] = [const { core::sync::atomic::AtomicU32::new(0) }; crate::abi::THREADS_MAX + 1];
fn limit() -> &'static core::sync::atomic::AtomicU32 { &TIMEOUTS[crate::sys::thread_index()] }

/// Runs `calls` with each word call in it giving up after `ms` milliseconds: for a server that may be busy with the
/// user, as the shell is (211-APP-0044). A reply that comes later is discarded. The limit is the calling thread's own; the
/// threads `mind::thread::spawn` did not start, such as a C library's, share the first thread's.
pub fn with_timeout<T>(ms: u32, calls: impl FnOnce() -> T) -> T {
    use core::sync::atomic::Ordering::Relaxed;
    let limit = limit();
    let before = limit.swap(ms, Relaxed);
    let result = calls();
    limit.store(before, Relaxed);
    result
}

// The PID of the task whose reply answered a thread's last call through these helpers (0: none yet).
static REPLIED: [core::sync::atomic::AtomicU64; crate::abi::THREADS_MAX + 1] = [const { core::sync::atomic::AtomicU64::new(0) }; crate::abi::THREADS_MAX + 1];

/// Who answered the calling thread's last call: a client tells a server started again behind the same endpoint from the one before by
/// it, whatever that server says of itself (MC-6.4, 801-NET-0085). Threads share it as they do `with_timeout`'s limit.
pub fn replied_by() -> u64 { REPLIED[crate::sys::thread_index()].load(core::sync::atomic::Ordering::Relaxed) }

fn replied(reply: &Received) { REPLIED[crate::sys::thread_index()].store(reply.sender, core::sync::atomic::Ordering::Relaxed) }

pub fn call(endpoint: Endpoint, words: [usize; 2], cap: Option<(usize, bool)>) -> Result<[usize; 2]> {
    let message = match cap {
        None => Message::new(words[0], words[1]),
        Some((handle, true)) => Message::new(words[0], words[1]).with_cap_moved(handle, PASSED),
        Some((handle, false)) => Message::new(words[0], words[1]).with_cap(handle, PASSED),
    };
    endpoint.call_timeout(&message, 0, limit().load(core::sync::atomic::Ordering::Relaxed)).map(|reply| { replied(&reply); reply.data })
}

/// Validates a reply; returns true for an empty option result.
pub fn check_reply(reply: &[usize; 2], used: [usize; 2], optional: bool) -> Result<bool> {
    let none = match reply[0] & 0xFF {
        STATUS_OK => false,
        STATUS_NONE if optional => true,
        _ => return Err(Error::Invalid),
    };
    let used = if none { [0, 0] } else { used };
    if reply[0] & !0xFF & !used[0] != 0 || reply[1] & !used[1] != 0 { return Err(Error::Invalid); }
    Ok(none)
}

/// A capability that is not accepted is dropped right away (MC-2.12).
pub fn discard(request: &Received, cap: usize) { if request.cap_received { let _ = ipc::drop_cap(cap); } }

pub fn header(request: &Received, cap: usize, major: usize) -> core::result::Result<(), Reject> {
    if !request.is_call || request.irq.is_some() { discard(request, cap); return Err(Reject::Invalid); }
    if (request.data[0] >> 8) & 0xFF != major { discard(request, cap); return Err(Reject::Version); }
    Ok(())
}

/// Unused bits must be zero and the capability must be present exactly when declared, of the declared kind.
pub fn body(request: &Received, cap: usize, used: [usize; 2], kind: usize, expects_cap: bool) -> core::result::Result<(), Reject> {
    let words = request.data;
    let clean = words[0] & !0xFFFF & !used[0] == 0 && words[1] & !used[1] == 0;
    let cap_ok = request.cap_received == expects_cap && (!expects_cap || crate::dev::cap_info(cap).0 == kind);
    if clean && cap_ok { Ok(()) } else { discard(request, cap); Err(Reject::Invalid) }
}

pub fn reply(words: [usize; 2]) -> Result<()> { ipc::reply(&Message::new(words[0], words[1])) }

/// Answers a request that failed `decode`.
pub fn reject(reason: Reject) -> Result<()> { reply([if reason == Reject::Version { STATUS_VERSION } else { STATUS_INVALID }, 0]) }

/// A case of an enumerated error; a system error code instead (the server could not encode its reply) is that error.
pub fn enum_code(code: usize) -> Result<usize> {
    if code >= crate::abi::ERR_FIRST { return Err(crate::sys::check(code).err().unwrap_or(Error::Invalid)); }
    Ok(code)
}

/// Errors of `result<T, E>` with an enum E: Some(case) for an error reply, None for any other status.
pub fn enum_error(reply: &[usize; 2]) -> Result<Option<usize>> {
    if reply[0] & 0xFF != STATUS_ERROR { return Ok(None); }
    if reply[0] >> 8 != 0 { return Err(Error::Invalid); }
    enum_code(reply[1]).map(Some)
}

/// A word call whose result is a capability: it lands in the caller's fixed slot `receive`. Returns the reply words
/// and whether a capability arrived.
pub fn call_receiving(endpoint: Endpoint, words: [usize; 2], cap: Option<(usize, bool)>, receive: usize) -> Result<([usize; 2], bool)> {
    let message = match cap {
        None => Message::new(words[0], words[1]),
        Some((handle, true)) => Message::new(words[0], words[1]).with_cap_moved(handle, PASSED),
        Some((handle, false)) => Message::new(words[0], words[1]).with_cap(handle, PASSED),
    };
    // Under `with_timeout` too, as calls with a buffer are (000-KRN-0075).
    endpoint.call_timeout(&message, receive, limit().load(core::sync::atomic::Ordering::Relaxed)).map(|reply| { replied(&reply); (reply.data, reply.cap_received) })
}

/// Checks the reply of a capability result: None when the capability arrived with an empty ok reply, Some(code) for an
/// error reply. A capability that came with anything but success is dropped.
pub fn check_cap_reply(reply: &[usize; 2], received: bool, receive: usize) -> Result<Option<usize>> {
    let outcome = match reply[0] & 0xFF {
        STATUS_OK if reply[0] == 0 && reply[1] == 0 && received => Ok(None),
        STATUS_ERROR if reply[0] >> 8 == 0 => Ok(Some(reply[1])),
        _ => Err(Error::Invalid),
    };
    if received && !matches!(outcome, Ok(None)) { let _ = ipc::drop_cap(receive); }
    outcome
}

/// Errors of `result<T, error-code>`: the code (a system error code) is in word 1.
pub fn check_error(reply: &[usize; 2]) -> Result<()> {
    if reply[0] & 0xFF == STATUS_ERROR { return Err(crate::sys::check(reply[1]).err().unwrap_or(Error::Invalid)); }
    Ok(())
}

/// A call whose data travels in `buffer` (request already encoded, `length` bytes). The server's access to the buffer
/// ends before the reply is read (revoke, MC-2.6): it cannot change the reply while the client decodes it.
pub fn call_buffer(endpoint: Endpoint, method: usize, buffer: &Wiped, length: usize) -> Result<[usize; 2]> {
    let cap = buffer.share()?;
    let reply = endpoint.call_timeout(&Message::new(method | length << 16, 0).with_cap(cap, 0), 0, limit().load(core::sync::atomic::Ordering::Relaxed));
    // Where either is refused the server may still reach the page: it is freed after this call, not kept for the next.
    buffer.lent.set(ipc::revoke(cap).is_err() | ipc::drop_cap(cap).is_err());
    let reply = reply?;
    replied(&reply);
    Ok(reply.data)
}

/// Checks a buffer reply: Some(length) of the payload, None for an empty option, the error of a fallible function.
pub fn buffer_reply(reply: &[usize; 2], max: usize, optional: bool, fallible: bool) -> Result<Option<usize>> {
    match reply[0] & 0xFF {
        STATUS_OK if reply[1] == 0 && reply[0] >> 16 <= max && reply[0] & 0xFF00 == 0 => Ok(Some(reply[0] >> 16)),
        STATUS_NONE if optional && reply[0] >> 8 == 0 && reply[1] == 0 => Ok(None),
        STATUS_ERROR if fallible => { check_error(reply)?; Err(Error::Invalid) }
        _ => Err(Error::Invalid),
    }
}

/// What a server needs to answer one request: the client's buffer for buffer calls, mapped once a reply writes into it
/// (`unmapped`: the reply's largest size, until then). Dropping it unmaps the buffer and frees the received capability.
pub struct Call { mapping: Option<Mapping>, cap: usize, received: bool, reply: usize, unmapped: Option<usize> }
impl Call {
    pub fn words(request: &Received, cap: usize) -> Self { Self { mapping: None, cap, received: request.cap_received, reply: 0, unmapped: None } }
    /// Keeps the right to answer this call later (IPC_SAVE_REPLY), its buffer mapped now: its slot takes the next request's.
    pub fn defer(&mut self) -> Result<()> {
        if let Some(max_reply) = self.unmapped.take() { self.mapping = Some(Mapping::new(self.cap).ok().filter(|m| m.len() >= max_reply).ok_or(Error::Invalid)?); }
        if self.reply == 0 { self.reply = ipc::save_reply()?; }
        Ok(())
    }
}

/// Sends the reply words to the caller of `call` (the last caller, or the saved one of a deferred call).
pub fn finish(call: Call, words: [usize; 2]) -> Result<()> { finish_message(call, Message::new(words[0], words[1])) }

/// Answers a capability result with the capability `handle` (copied, or moved when `moved`).
pub fn finish_cap(call: Call, handle: usize, moved: bool) -> Result<()> {
    let message = if moved { Message::new(STATUS_OK, 0).with_cap_moved(handle, PASSED) } else { Message::new(STATUS_OK, 0).with_cap(handle, PASSED) };
    finish_message(call, message)
}

fn finish_message(call: Call, message: Message) -> Result<()> {
    let saved = call.reply; drop(call);
    if saved == 0 { ipc::reply(&message) } else { ipc::reply_saved(saved, &message) }
}
impl Drop for Call {
    fn drop(&mut self) { drop(self.mapping.take()); if self.received { let _ = ipc::drop_cap(self.cap); } }
}

/// Server side of a buffer call: checks the header and the buffer, then copies the request into private memory before
/// anything is decoded (the client could change its buffer meanwhile, MC-2.11). Returns the call and the copy length.
pub fn take_buffer<const M: usize>(request: &Received, cap: usize, max_reply: usize, copy: &mut [u8; M]) -> core::result::Result<(Call, usize), Reject> {
    let mut call = Call { mapping: None, cap, received: request.cap_received, reply: 0, unmapped: None };
    let length = request.data[0] >> 16;
    if request.data[1] != 0 || length > M || length >> 32 != 0 || !request.cap_received || crate::dev::cap_info(cap).0 != CAP_KIND_MEMORY { return Err(Reject::Invalid); }
    // A request with no input maps nothing yet: `empty`, `none` and errors go in the words, with no map and unmap of the
    // client's page, which cost a server about 170 us on the H5 (100004-KRN-0327).
    if length == 0 { call.unmapped = Some(max_reply); return Ok((call, 0)); }
    let mapping = Mapping::new(cap).map_err(|_| Reject::Invalid)?;
    if mapping.len() < length || mapping.len() < max_reply { return Err(Reject::Invalid); }
    copy[..length].copy_from_slice(&mapping.as_slice()[..length]);
    call.mapping = Some(mapping);
    Ok((call, length))
}

/// Answers a buffer call: `encode` writes the result into the client's buffer.
pub fn reply_buffer(mut call: Call, encode: impl FnOnce(&mut super::codec::Writer) -> Option<()>) -> Result<()> {
    // A buffer left unmapped is mapped now, and refused as `take_buffer` would have if it cannot hold the reply.
    if let Some(max_reply) = call.unmapped.take() {
        match Mapping::new(call.cap) { Ok(mapping) if mapping.len() >= max_reply => call.mapping = Some(mapping), _ => return finish(call, [STATUS_INVALID, 0]) }
    }
    let Some(mapping) = call.mapping.as_mut() else { return finish(call, [STATUS_INVALID, 0]) };
    let mut writer = super::codec::Writer::new(mapping.as_mut_slice());
    let words = match encode(&mut writer) { Some(()) => [writer.len() << 16, 0], None => [STATUS_ERROR, crate::abi::ERR_NO_MEMORY] };
    finish(call, words)
}
/// Answers with an empty option.
pub fn reply_none(call: Call) -> Result<()> { finish(call, [STATUS_NONE, 0]) }
/// Answers a fallible function with its error.
pub fn reply_error(call: Call, error: Error) -> Result<()> { finish(call, [STATUS_ERROR, error.code()]) }
/// Answers a function with an enumerated error with the case `code`.
pub fn reply_code(call: Call, code: usize) -> Result<()> { finish(call, [STATUS_ERROR, code]) }
