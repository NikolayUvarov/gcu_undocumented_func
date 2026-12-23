//! The parser service's client side (109-NET-0008, idl/parse.wit): typed HTTP heads to and from `mind::http::Head`, and
//! a `mind::http::Parser` that asks the service, so a program that holds the network and its files parses no response
//! head itself (MC-11.11). `mind::http::get` checks whatever comes back against what it asked for (MC-11.5). Release
//! channels and boot manifests to and from `mind::release` (351-NET-0011): the updater encodes what comes back again
//! and compares it with the signed bytes. A `Session` is a parser process of one session's own (109-NET-0010). Request
//! heads to and from `mind::http_serve::Request` (2.1, 110-NET-0070), for a server that parses none itself.
use crate::http::{self, Encoding, Field, Head, Range, RetryAfter};
use crate::http_serve::{self, Bad};
use crate::idl::codec::{List, Text};
use crate::idl::parse::{self, ContentCoding, HttpMethod, HttpRefusal, HttpRequest, HttpResponse, RetryKind};
use crate::ipc::{Endpoint, Message};
use crate::release;
use core::sync::atomic::{AtomicUsize, Ordering};

/// A head as parse.wit 5.0's `http-response` carries it (750-NET-0019, 000-NET-0047, 801-NET-0080).
pub fn to_response(head: &Head) -> HttpResponse {
    let (has_range, range_unsatisfied, range_start, range_end, range_total) = match head.range {
        None => (false, false, 0, 0, 0),
        Some(Range::Bytes { start, end, total }) => (true, false, start, end, total),
        Some(Range::Unsatisfied { total }) => (true, true, 0, 0, total),
    };
    let encoding = match head.encoding { Encoding::Identity => ContentCoding::Identity, Encoding::Gzip => ContentCoding::Gzip, Encoding::Deflate => ContentCoding::Deflate, Encoding::Other => ContentCoding::Other };
    let (retry, retry_after) = match head.retry_after { None => (RetryKind::None, 0), Some(RetryAfter::Seconds(s)) => (RetryKind::Seconds, s), Some(RetryAfter::Date(d)) => (RetryKind::Date, d) };
    HttpResponse { status: head.status, has_length: head.length.is_some(), length: head.length.unwrap_or(0), has_range, range_unsatisfied, range_start, range_end, range_total,
                   chunked: head.chunked, close: head.close, encoding, media: Text::new(head.media.as_str()).unwrap_or_default(),
                   location: Text::new(head.location.as_str()).unwrap_or_default(), retry, retry_after, has_date: head.date.is_some(), date: head.date.unwrap_or(0) }
}

/// A request head as parse.wit 2.1's `http-request` carries it, or its refusal (110-NET-0070).
pub fn to_request(parsed: &Result<http_serve::Request, Bad>) -> HttpRequest {
    let refused = |refusal| HttpRequest { refusal, ..HttpRequest::default() };
    match parsed {
        Err(Bad::Malformed) => refused(HttpRefusal::Malformed),
        Err(Bad::Method) => refused(HttpRefusal::Method),
        Err(Bad::Version) => refused(HttpRefusal::Version),
        Err(Bad::NoHost) => refused(HttpRefusal::NoHost),
        Err(Bad::TooManyHeaders) => refused(HttpRefusal::TooManyHeaders),
        Err(Bad::TooLong) => refused(HttpRefusal::TooLong),
        Ok(r) => HttpRequest {
            refusal: HttpRefusal::None, method: if r.method == http_serve::Method::Get { HttpMethod::Get } else { HttpMethod::Head },
            target: Text::new(r.target.as_str()).unwrap_or_default(), http11: r.http11, keep_alive: r.keep_alive,
            range: Text::new(r.range.as_str()).unwrap_or_default(), if_none_match: Text::new(r.if_none_match.as_str()).unwrap_or_default(), body: r.body,
        },
    }
}

/// The head a parser's `http-request` says, or its refusal; Malformed if its fields are not what a head may carry.
pub fn from_request(r: &HttpRequest) -> Result<http_serve::Request, Bad> {
    Err(match r.refusal {
        HttpRefusal::Malformed => Bad::Malformed, HttpRefusal::Method => Bad::Method, HttpRefusal::Version => Bad::Version,
        HttpRefusal::NoHost => Bad::NoHost, HttpRefusal::TooManyHeaders => Bad::TooManyHeaders, HttpRefusal::TooLong => Bad::TooLong,
        HttpRefusal::None => {
            fn text<const N: usize>(s: &str) -> Result<http_serve::Text<N>, Bad> { http_serve::Text::new(s).ok_or(Bad::Malformed) }
            let target = text(r.target.as_str())?;
            if target.is_empty() { return Err(Bad::Malformed); }
            let method = if r.method == HttpMethod::Get { http_serve::Method::Get } else { http_serve::Method::Head };
            return Ok(http_serve::Request { method, target, http11: r.http11, keep_alive: r.keep_alive, range: text(r.range.as_str())?,
                                            if_none_match: text(r.if_none_match.as_str())?, body: r.body });
        }
    })
}

/// The head a parser's `http-response` says; None if its media type or location is not what a head may carry.
pub fn from_response(r: &HttpResponse) -> Option<Head> {
    let range = match (r.has_range, r.range_unsatisfied) {
        (false, _) => None,
        (true, true) => Some(Range::Unsatisfied { total: r.range_total }),
        (true, false) => Some(Range::Bytes { start: r.range_start, end: r.range_end, total: r.range_total }),
    };
    let encoding = match r.encoding { ContentCoding::Identity => Encoding::Identity, ContentCoding::Gzip => Encoding::Gzip, ContentCoding::Deflate => Encoding::Deflate, ContentCoding::Other => Encoding::Other };
    let retry_after = match r.retry { RetryKind::None => None, RetryKind::Seconds => Some(RetryAfter::Seconds(r.retry_after)), RetryKind::Date => Some(RetryAfter::Date(r.retry_after)) };
    Some(Head { status: r.status, length: r.has_length.then_some(r.length), range, chunked: r.chunked, close: r.close, encoding,
                media: Field::new(r.media.as_str())?, location: Field::new(r.location.as_str())?, retry_after, date: r.has_date.then_some(r.date) })
}

/// A `mind::http::Parser` that asks the parser service at the endpoint (`SLOT_PARSE` in a program that asked for it).
pub struct Service(pub Endpoint);

impl http::Parser for Service {
    fn head(&mut self, head: &[u8]) -> Result<Head, http::Error> {
        match parse::http_response(self.0, head) {
            Ok(Ok(record)) => from_response(&record).ok_or(http::Error::Head),
            Ok(Err(parse::Error::Malformed)) => Err(http::Error::Head),
            Err(_) => Err(http::Error::Parser),
        }
    }
}

/// A parser process of one session's own (109-NET-0010, Appendix B.6): the loader starts `parse` as a helper that holds
/// nothing but this session's endpoint, and it ends when the session is dropped (or `end` is called), or after 30 s
/// without a request. The session keeps only a copy that calls, so a call to a helper that has ended fails at once,
/// and the session starts another and asks again. Where the loader starts no helper (no endpoint left in this
/// program's quota, or the loader refuses), the session uses the shared service at `shared`.
pub struct Session { endpoint: Endpoint, pid: Option<u64>, loader: Option<Endpoint>, restarts: u32 }

/// Why a session got no parser of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOwn { Endpoint(crate::sys::Error), Loader(crate::idl::loader::Error), Call(crate::sys::Error) }

impl Session {
    /// A parser of the session's own, which the loader starts as a helper.
    pub fn own(loader: Endpoint) -> Result<Self, NotOwn> {
        let created = loop {
            match Endpoint::create() {
                // A helper this program just ended may hold its endpoint in the quota until the kernel reaps it.
                Err(crate::sys::Error::Other(crate::abi::ERR_LIMIT)) if recently_ended() => { crate::time::sleep(2); }
                other => break other.map_err(NotOwn::Endpoint)?,
            }
        };
        // The helper's copy alone can receive; this program keeps one that calls and lends its head's pages, so that with
        // the helper gone the kernel finds no receiver and fails the call (ERR_PEER) instead of letting it wait for ever.
        let calls = crate::ipc::mint(created.0, crate::abi::CAP_WRITE | crate::abi::CAP_GRANT, 0, 0).map_err(NotOwn::Endpoint);
        let started = calls.and_then(|calls| crate::ipc::mint(created.0, crate::abi::CAP_READ | crate::abi::CAP_WRITE, 0, 0).map_err(NotOwn::Endpoint).and_then(|lent| {
            let pid = crate::idl::loader::helper(loader, crate::idl::loader::HelperKind::Parse, lent);
            let _ = crate::ipc::drop_cap(lent);
            match pid { Ok(Ok(pid)) => Ok((calls, pid)), Ok(Err(error)) => Err(NotOwn::Loader(error)), Err(error) => Err(NotOwn::Call(error)) }
        }).inspect_err(|_| { let _ = crate::ipc::drop_cap(calls); }));
        let _ = crate::ipc::drop_cap(created.0);
        started.map(|(calls, pid)| Self { endpoint: Endpoint(calls), pid: Some(pid), loader: Some(loader), restarts: 0 })
    }

    /// The shared service at `endpoint`, for a session that got no parser of its own.
    pub fn shared(endpoint: Endpoint) -> Self { Self { endpoint, pid: None, loader: None, restarts: 0 } }

    /// How many times its own parser had ended (30 s without a request) and another was started.
    pub fn restarts(&self) -> u32 { self.restarts }

    /// A parser of the session's own, else the shared service at `shared`.
    pub fn start(loader: Endpoint, shared: Endpoint) -> Self { Self::own(loader).unwrap_or(Self::shared(shared)) }

    /// Where the session's requests go: its own parser's endpoint, or the shared service's.
    pub fn endpoint(&self) -> Endpoint { self.endpoint }

    /// The PID of the session's own parser; None when it uses the shared service.
    pub fn pid(&self) -> Option<u64> { self.pid }

    /// Restarts the session's own `--session` helper after an idle exit (30 s without a request).
    pub fn restart_own(&mut self) -> bool {
        let Some(loader) = self.loader else { return false };
        if self.pid.is_none() { return false; }
        if let Some(pid) = self.pid.take() { end_own(self.endpoint, pid); }
        let restarts = self.restarts + 1;
        match Self::own(loader) {
            Ok(next) => { *self = next; self.restarts = restarts; true }
            Err(_) => false,
        }
    }
}

/// Ends a session's own parser: a message that is not a call, then this program's capability goes.
pub fn end_session(endpoint: Endpoint) {
    let _ = endpoint.send_timeout(&Message::new(0, 0), 100);
    let _ = crate::ipc::drop_cap(endpoint.0);
}

/// When this program last ended a parser of its own (uptime in ms; 0: never).
static ENDED_AT: AtomicUsize = AtomicUsize::new(0);
/// How long an ended helper's task is waited for.
const ENDING_MS: usize = 1000;
/// How long after that its endpoint may still count in this program's quota: the kernel frees an endpoint nobody holds
/// on its reap pass, when the boot CPU is idle (109-KRN-0133).
const REAP_MS: usize = 3000;

fn recently_ended() -> bool {
    let at = ENDED_AT.load(Ordering::Relaxed);
    at != 0 && crate::time::uptime_ms().saturating_sub(at) < REAP_MS
}

// Ends the session's own parser and waits, within ENDING_MS, until its task has ended; the next session then waits for
// the kernel to free the endpoint (`own`).
fn end_own(endpoint: Endpoint, pid: u64) {
    end_session(endpoint);
    let started = crate::time::uptime_ms();
    while crate::process::alive(pid) && crate::time::uptime_ms().saturating_sub(started) < ENDING_MS { crate::time::sleep(2); }
    ENDED_AT.store(crate::time::uptime_ms().max(1), Ordering::Relaxed);
}

impl Drop for Session {
    fn drop(&mut self) { if let Some(pid) = self.pid.take() { end_own(self.endpoint, pid); } }
}

impl http::Parser for Session {
    fn head(&mut self, head: &[u8]) -> Result<Head, http::Error> {
        match (Service(self.endpoint).head(head), self.loader) {
            // Its own parser could not be reached, as when it ended after 30 s idle: another one, asked once more.
            (Err(http::Error::Parser), Some(loader)) if self.pid.is_some() => {
                if let Some(pid) = self.pid.take() { end_own(self.endpoint, pid); }
                let restarts = self.restarts + 1;
                *self = Self::own(loader).map_err(|_| http::Error::Parser)?;
                self.restarts = restarts;
                Service(self.endpoint).head(head)
            }
            (result, _) => result,
        }
    }
}

/// The record of a channel `mind::release` read.
pub fn channel_record(channel: &release::Channel, signed: &release::Signed) -> parse::Channel {
    let mut manifests = List::default();
    for (arch, digest) in &channel.manifests[..channel.count] {
        manifests.push(parse::ManifestRef { arch: Text::new(arch.as_str()).unwrap_or_default(), digest: List::from_slice(digest).unwrap_or_default() });
    }
    parse::Channel {
        name: Text::new(channel.name.as_str()).unwrap_or_default(), version: channel.version, minimum: channel.minimum,
        expires: Text::new(core::str::from_utf8(&channel.expires).unwrap_or("")).unwrap_or_default(), manifests,
        signed: signed.body as u32, signatures: signature_records(signed),
    }
}

fn signature_records(signed: &release::Signed) -> List<parse::Signature, { release::SIGNATURES_MAX }> {
    let mut list = List::default();
    for s in signed.signatures() {
        list.push(parse::Signature { key: List::from_slice(&s.key).unwrap_or_default(), value: List::from_slice(&s.value).unwrap_or_default() });
    }
    list
}

// The signatures of a record, if each has its form.
fn signed_from(body: u32, records: &[parse::Signature]) -> Option<release::Signed> {
    let mut signed = release::Signed { body: body as usize, signatures: [release::Signature { key: [0; 32], value: [0; 64] }; release::SIGNATURES_MAX], count: 0 };
    for (slot, s) in signed.signatures.iter_mut().zip(records) {
        *slot = release::Signature { key: s.key.as_slice().try_into().ok()?, value: s.value.as_slice().try_into().ok()? };
    }
    signed.count = records.len().min(release::SIGNATURES_MAX);
    Some(signed)
}

/// The record of a key file `mind::release` read (parse.wit 4.0, 351-UPD-0026, 0027).
pub fn keys_record(keys: &release::Keys, signed: &release::Signed) -> parse::KeyFile {
    let mut roles = List::default();
    for role in &keys.roles {
        let mut list = List::default();
        for key in role.keys() { list.push(parse::PublicKey { key: List::from_slice(key).unwrap_or_default() }); }
        roles.push(parse::Role { keys: list, threshold: role.threshold });
    }
    parse::KeyFile {
        version: keys.version, expires: Text::new(core::str::from_utf8(&keys.expires).unwrap_or("")).unwrap_or_default(), roles,
        signed: signed.body as u32, signatures: signature_records(signed),
    }
}

/// A key file from the service's record, if every field has its form: still to be compared with the signed bytes.
pub fn keys_from(record: &parse::KeyFile) -> Option<(release::Keys, release::Signed)> {
    if record.roles.as_slice().len() != release::ROLES.len() { return None; }
    let mut roles = [release::Role::EMPTY; release::ROLES.len()];
    for (role, r) in roles.iter_mut().zip(record.roles.as_slice()) {
        for (slot, k) in role.keys.iter_mut().zip(r.keys.as_slice()) { *slot = k.key.as_slice().try_into().ok()?; }
        role.count = r.keys.as_slice().len().min(release::ROLE_KEYS);
        role.threshold = r.threshold;
    }
    let keys = release::Keys { version: record.version, expires: record.expires.as_str().as_bytes().try_into().ok()?, roles };
    Some((keys, signed_from(record.signed, record.signatures.as_slice())?))
}

/// A channel from the service's record, if every field has its form. Its encoding is still to be compared with the
/// signed bytes before anything in it is trusted.
pub fn channel_from(record: &parse::Channel) -> Option<(release::Channel, release::Signed)> {
    let mut manifests = [(release::Text::EMPTY, [0u8; 32]); release::ARCHES];
    for (slot, m) in manifests.iter_mut().zip(record.manifests.as_slice()) {
        *slot = (release::Text::new(m.arch.as_str().as_bytes())?, m.digest.as_slice().try_into().ok()?);
    }
    let channel = release::Channel {
        name: release::Text::new(record.name.as_str().as_bytes())?, version: record.version, minimum: record.minimum,
        expires: record.expires.as_str().as_bytes().try_into().ok()?, manifests, count: record.manifests.as_slice().len(),
    };
    Some((channel, signed_from(record.signed, record.signatures.as_slice())?))
}

/// The record of a manifest `mind::release` read: its header lines, its number of files, and up to `PAGE` from `start`.
pub fn manifest_record(manifest: &release::Manifest, start: u32) -> parse::Manifest {
    let mut headers = List::default();
    for line in (0..manifest.headers()).filter_map(|i| manifest.header(i)) {
        headers.push(Text::new(core::str::from_utf8(line).unwrap_or("")).unwrap_or_default());
    }
    let mut page = List::default();
    for file in (start as usize..manifest.files()).take(PAGE).filter_map(|i| manifest.file(i)) {
        page.push(parse::File { path: Text::new(file.path.as_str()).unwrap_or_default(), size: file.size, digest: List::from_slice(&file.digest).unwrap_or_default(), flags: file.flags, mib: file.mib });
    }
    parse::Manifest { headers, files: manifest.files() as u32, page }
}

/// A file line from the service's record, if every field has its form.
pub fn file_from(record: &parse::File) -> Option<release::File> {
    Some(release::File { path: release::Text::new(record.path.as_str().as_bytes())?, size: record.size, digest: record.digest.as_slice().try_into().ok()?, flags: record.flags, mib: record.mib })
}

/// File lines in one reply of `manifest` (idl/parse.wit).
pub const PAGE: usize = 8;

/// Why the service's reading of a release file was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No parser service answered.
    Service,
    /// The service found the bytes malformed.
    Malformed,
    /// The service's answer does not make exactly the bytes: it is not to be trusted.
    Lied,
}

/// A channel file read by the service at `endpoint`, taken only if its answer makes exactly `file` (`release::channel_is`).
/// The signature is still to be verified over the file's first `signed.body` bytes.
pub fn read_channel(endpoint: Endpoint, file: &[u8]) -> Result<(release::Channel, release::Signed), Refused> {
    let record = match parse::channel(endpoint, file) { Ok(Ok(record)) => record, Ok(Err(_)) => return Err(Refused::Malformed), Err(_) => return Err(Refused::Service) };
    let (channel, signed) = channel_from(&record).ok_or(Refused::Lied)?;
    if release::channel_is(file, &channel, &signed) { Ok((channel, signed)) } else { Err(Refused::Lied) }
}

/// A key file read by the service at `endpoint`, taken only if its fields and signatures encode again to exactly `file`
/// (351-UPD-0026). Which signatures count is the caller's.
pub fn read_keys(endpoint: Endpoint, file: &[u8]) -> Result<(release::Keys, release::Signed), Refused> {
    let record = match parse::keys(endpoint, file) { Ok(Ok(record)) => record, Ok(Err(_)) => return Err(Refused::Malformed), Err(_) => return Err(Refused::Service) };
    let (keys, signed) = keys_from(&record).ok_or(Refused::Lied)?;
    if release::keys_is(file, &keys, &signed) { Ok((keys, signed)) } else { Err(Refused::Lied) }
}

/// The record of a timestamp file `mind::release` read (parse.wit 4.1, 351-UPD-0028).
pub fn timestamp_record(stamp: &release::Timestamp, signed: &release::Signed) -> parse::Timestamp {
    parse::Timestamp {
        channel: Text::new(stamp.channel.as_str()).unwrap_or_default(), digest: List::from_slice(&stamp.digest).unwrap_or_default(),
        expires: Text::new(core::str::from_utf8(&stamp.expires).unwrap_or("")).unwrap_or_default(), version: stamp.version,
        signed: signed.body as u32, signatures: signature_records(signed),
    }
}

/// A timestamp from the service's record, if every field has its form: still to be compared with the signed bytes.
pub fn timestamp_from(record: &parse::Timestamp) -> Option<(release::Timestamp, release::Signed)> {
    let stamp = release::Timestamp {
        channel: release::Text::new(record.channel.as_str().as_bytes())?, digest: record.digest.as_slice().try_into().ok()?,
        expires: record.expires.as_str().as_bytes().try_into().ok()?, version: record.version,
    };
    Some((stamp, signed_from(record.signed, record.signatures.as_slice())?))
}

/// A timestamp file read by the service at `endpoint`, taken only if its fields and signatures encode again to exactly
/// `file` (351-UPD-0028). Which signatures count is the caller's.
pub fn read_timestamp(endpoint: Endpoint, file: &[u8]) -> Result<(release::Timestamp, release::Signed), Refused> {
    let record = match parse::timestamp(endpoint, file) { Ok(Ok(record)) => record, Ok(Err(_)) => return Err(Refused::Malformed), Err(_) => return Err(Refused::Service) };
    let (stamp, signed) = timestamp_from(&record).ok_or(Refused::Lied)?;
    if release::timestamp_is(file, &stamp, &signed) { Ok((stamp, signed)) } else { Err(Refused::Lied) }
}

/// The record of a recovery order `mind::release` read (parse.wit 4.2, 351-UPD-0030).
pub fn order_record(order: &release::Order, signed: &release::Signed) -> parse::RecoveryOrder {
    parse::RecoveryOrder {
        channel: Text::new(order.channel.as_str()).unwrap_or_default(),
        expires: Text::new(core::str::from_utf8(&order.expires).unwrap_or("")).unwrap_or_default(),
        floor: order.floor, sequence: order.sequence, version: order.version, signed: signed.body as u32, signatures: signature_records(signed),
    }
}

/// A recovery order read by the service at `endpoint`, taken only if its fields and signatures encode again to exactly
/// `file` (351-UPD-0030). Which signatures count is the caller's.
pub fn read_order(endpoint: Endpoint, file: &[u8]) -> Result<(release::Order, release::Signed), Refused> {
    let record = match parse::order(endpoint, file) { Ok(Ok(record)) => record, Ok(Err(_)) => return Err(Refused::Malformed), Err(_) => return Err(Refused::Service) };
    let order = release::Order {
        channel: release::Text::new(record.channel.as_str().as_bytes()).ok_or(Refused::Lied)?,
        expires: record.expires.as_str().as_bytes().try_into().map_err(|_| Refused::Lied)?,
        floor: record.floor, sequence: record.sequence, version: record.version,
    };
    let signed = signed_from(record.signed, record.signatures.as_slice()).ok_or(Refused::Lied)?;
    if release::order_is(file, &order, &signed) { Ok((order, signed)) } else { Err(Refused::Lied) }
}

/// A boot manifest read by the service at `endpoint` a page at a time, taken only if its header lines and its files,
/// encoded again, make exactly `text`; `each` sees every file in order (and may act only once this returns Ok). Gives
/// the number of header lines and of files.
pub fn read_manifest(endpoint: Endpoint, text: &[u8], mut each: impl FnMut(&release::File)) -> Result<(usize, usize), Refused> {
    let mut rebuild = release::Rebuild::new(text);
    let (mut headers, mut files, mut start) = (0, None, 0u32);
    loop {
        let page = match parse::manifest(endpoint, text, start) { Ok(Ok(page)) => page, Ok(Err(_)) => return Err(Refused::Malformed), Err(_) => return Err(Refused::Service) };
        let total = *files.get_or_insert(page.files);
        let expected = (total.saturating_sub(start) as usize).min(PAGE);
        if page.files != total || page.page.as_slice().len() != expected { return Err(Refused::Lied); }
        if start == 0 {
            headers = page.headers.as_slice().len();
            if !page.headers.as_slice().iter().all(|line| rebuild.line(line.as_str().as_bytes())) { return Err(Refused::Lied); }
        }
        for record in page.page.as_slice() {
            let file = file_from(record).ok_or(Refused::Lied)?;
            if !rebuild.file(&file) { return Err(Refused::Lied); }
            each(&file);
        }
        start += expected as u32;
        if expected < PAGE || start == total { break; }
    }
    if rebuild.done() { Ok((headers, files.unwrap_or(0) as usize)) } else { Err(Refused::Lied) }
}

/// The record of model `index` of a model manifest (`mind::models`), with up to 8 of its files from `start`.
pub fn model_record(text: &[u8], index: u32, start: u32) -> Result<parse::Model, crate::models::Malformed> {
    let mut files = [crate::models::File::EMPTY; 8];
    let (count, model, n) = crate::models::read(text, index as usize, start as usize, &mut files)?;
    let mut page = List::default();
    for f in &files[..n] {
        page.push(parse::ModelFile { path: Text::new(f.path.as_str()).unwrap_or_default(), size: f.size, sha256: List::from_slice(&f.sha256).unwrap_or_default() });
    }
    Ok(parse::Model { models: count as u32, id: Text::new(model.id.as_str()).unwrap_or_default(), entry_start: model.start as u32,
                      entry_length: (model.end - model.start) as u32, files: model.files as u32, page })
}

/// Zero-`alloc` WHATWG HTML5 tokenizer and tree builder (`parse.wit` 5.2, 261-NET-0119, 255-COM-0008).
pub mod html_whatwg {
    include!("html_whatwg.rs");
}

/// Zero-`alloc` RFC 5322 / MIME and IMAP4rev2 session parser (`parse.wit` 5.3, 261-NET-0119).
pub mod mail_session_parse {
    include!("mail_session_parse.rs");
}

/// Extracts `Content-Type` `charset` (lower case) and `Set-Cookie` header line `index` (`0..cookies`, capped at 16)
/// from a validated HTTP response head (`parse.wit` 5.2 `http-response-extra`).
pub fn http_response_extra_record(head: &[u8], index: u16) -> Result<parse::HttpHeadExtra, http::Error> {
    let parsed = http::parse_head(head)?;
    let mut charset_buf = [0u8; 40];
    let mut charset_len = 0usize;
    let mut cookies = 0u16;
    let mut chosen: Option<&str> = None;

    for raw_line in head.split(|&b| b == b'\n').skip(1) {
        let line = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
        let Some(colon) = line.iter().position(|&b| b == b':') else { continue };
        let name = &line[..colon];
        let val = core::str::from_utf8(&line[colon + 1..]).unwrap_or("").trim();
        if name.eq_ignore_ascii_case(b"set-cookie") {
            if !val.is_empty() && val.len() <= 2048 && cookies < 16 {
                if cookies == index {
                    chosen = Some(val);
                }
                cookies += 1;
            }
        } else if name.eq_ignore_ascii_case(b"content-type") {
            for param in val.split(';').skip(1) {
                if let Some((k, v)) = param.split_once('=') {
                    if k.trim().eq_ignore_ascii_case("charset") {
                        let cs = v.trim().trim_matches('"').trim();
                        if !cs.is_empty() && cs.len() <= charset_buf.len() {
                            for (dst, src) in charset_buf.iter_mut().zip(cs.bytes()) {
                                *dst = src.to_ascii_lowercase();
                            }
                            charset_len = cs.len();
                        }
                    }
                }
            }
        }
    }

    let charset_str = core::str::from_utf8(&charset_buf[..charset_len]).unwrap_or("");
    Ok(parse::HttpHeadExtra {
        response: to_response(&parsed),
        cookies,
        charset: Text::new(charset_str).unwrap_or_default(),
        cookie: Text::new(chosen.unwrap_or("")).unwrap_or_default(),
    })
}

/// Fills `out` with up to 32 pre-order DOM nodes from `start` (`parse.wit` 5.2 `html` / `html-session`).
pub fn fill_html_page(arena: &html_whatwg::HtmlArena, start: u32, out: &mut parse::HtmlPage) {
    *out = parse::HtmlPage::default();
    out.nodes = arena.ordered_count as u32;
    out.attrs = arena.ordered_attr_count as u32;
    out.truncated = arena.truncated;
    let from = (start as usize).min(arena.ordered_count);
    let end = (from + 32).min(arena.ordered_count);
    for rank in from..end {
        let raw_id = arena.order[rank];
        let n = &arena.nodes[raw_id as usize];
        let kind = match n.kind {
            html_whatwg::DomKind::Document => parse::HtmlKind::Document,
            html_whatwg::DomKind::Doctype => parse::HtmlKind::Doctype,
            html_whatwg::DomKind::Element => parse::HtmlKind::Element,
            html_whatwg::DomKind::Text => parse::HtmlKind::Text,
            html_whatwg::DomKind::Comment => parse::HtmlKind::Comment,
            html_whatwg::DomKind::Fragment => parse::HtmlKind::Fragment,
        };
        let ns = match n.ns {
            html_whatwg::DomNs::Html => parse::HtmlNs::Html,
            html_whatwg::DomNs::Svg => parse::HtmlNs::Svg,
            html_whatwg::DomNs::MathMl => parse::HtmlNs::Mathml,
        };
        let parent_rank = if n.parent == html_whatwg::NONE_ID {
            u16::MAX
        } else {
            arena.rank_of[n.parent as usize]
        };
        let tag_full = arena.node_name(raw_id);
        let tag_piece = html_whatwg::utf8_piece(tag_full, 0, 64).unwrap_or("");
        let txt_full = arena.node_text(raw_id);
        let txt_piece = html_whatwg::utf8_piece(txt_full, 0, 192).unwrap_or("");
        out.page.push(parse::HtmlNode {
            kind,
            ns,
            flags: n.flags,
            parent: parent_rank,
            tag: Text::new(tag_piece).unwrap_or_default(),
            attr_count: n.attr_count,
            first_attr: arena.first_ordered_attr[rank],
            text_len: txt_full.len() as u32,
            text: Text::new(txt_piece).unwrap_or_default(),
        });
    }
}

/// Fills `out` with up to 32 attributes in pre-order node order from `start` (`parse.wit` 5.2 `html-attrs` / `html-session-attrs`).
pub fn fill_html_attr_page(arena: &html_whatwg::HtmlArena, start: u32, out: &mut parse::HtmlAttrPage) {
    *out = parse::HtmlAttrPage::default();
    out.attrs = arena.ordered_attr_count as u32;
    let from = (start as usize).min(arena.ordered_attr_count);
    let end = (from + 32).min(arena.ordered_attr_count);
    for idx in from..end {
        let raw_attr_idx = arena.ordered_attrs[idx] as usize;
        let a = &arena.attrs[raw_attr_idx];
        let owner_rank = if (a.owner as usize) < arena.node_count {
            arena.rank_of[a.owner as usize]
        } else {
            u16::MAX
        };
        let name_full = arena.slice(a.name_off, a.name_len as u32);
        let name_piece = html_whatwg::utf8_piece(name_full, 0, 64).unwrap_or("");
        let val_full = arena.slice(a.val_off, a.val_len);
        let val_piece = html_whatwg::utf8_piece(val_full, 0, 192).unwrap_or("");
        out.page.push(parse::HtmlAttr {
            node: owner_rank,
            name: Text::new(name_piece).unwrap_or_default(),
            value_len: val_full.len() as u32,
            value: Text::new(val_piece).unwrap_or_default(),
        });
    }
}

/// Reads a UTF-8 piece (at most 1024 bytes, cut at a character boundary) from `offset` of pre-order node `index`'s
/// text/comment (`is_attr == false`) or pre-order attribute `index`'s value (`is_attr == true`).
pub fn html_piece_record(
    arena: &html_whatwg::HtmlArena,
    is_attr: bool,
    index: u32,
    offset: u32,
) -> Option<parse::HtmlPiece> {
    let full = if is_attr {
        let ord_idx = index as usize;
        if ord_idx >= arena.ordered_attr_count {
            return None;
        }
        let raw_attr = &arena.attrs[arena.ordered_attrs[ord_idx] as usize];
        arena.slice(raw_attr.val_off, raw_attr.val_len)
    } else {
        let rank = index as usize;
        if rank >= arena.ordered_count {
            return None;
        }
        let raw_id = arena.order[rank];
        arena.node_text(raw_id)
    };
    let piece = html_whatwg::utf8_piece(full, offset as usize, 1024)?;
    Some(parse::HtmlPiece {
        length: full.len() as u32,
        piece: Text::new(piece)?,
    })
}

#[cfg(feature = "alloc")]
mod html_client {
    use super::*;
    use crate::html::{whatwg, DomAttr, DomNode, ParsedDom};
    use alloc::string::String;
    use alloc::vec::Vec;

    const HTML_CHUNK_MAX: usize = 60_000;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum HtmlIpcError {
        Service,
        Malformed,
    }

    #[inline(never)]
    fn ipc_head_extra(ep: Endpoint, raw_head: &[u8], idx: u16) -> Result<parse::HttpHeadExtra, http::Error> {
        match parse::http_response_extra(ep, raw_head, idx) {
            Ok(Ok(extra)) => Ok(extra),
            Ok(Err(parse::Error::Malformed)) => Err(http::Error::Head),
            Err(_) => Err(http::Error::Parser),
        }
    }

    #[inline(never)]
    fn fetch_node_page(
        ep: Endpoint,
        stateless_slice: Option<&[u8]>,
        start: u32,
        nodes: &mut Vec<DomNode>,
    ) -> Result<(u32, u32, bool, u32), HtmlIpcError> {
        let reply = match stateless_slice {
            None => parse::html_session(ep, start),
            Some(page_bytes) => parse::html(ep, page_bytes, start),
        };
        let page = match reply {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(HtmlIpcError::Malformed),
            Err(_) => return Err(HtmlIpcError::Service),
        };
        let got = page.page.as_slice().len() as u32;
        for (rel, n) in page.page.as_slice().iter().enumerate() {
            let rank = start + rel as u32;
            let kind = match n.kind {
                parse::HtmlKind::Document => whatwg::DomKind::Document,
                parse::HtmlKind::Doctype => whatwg::DomKind::Doctype,
                parse::HtmlKind::Element => whatwg::DomKind::Element,
                parse::HtmlKind::Text => whatwg::DomKind::Text,
                parse::HtmlKind::Comment => whatwg::DomKind::Comment,
                parse::HtmlKind::Fragment => whatwg::DomKind::Fragment,
            };
            let ns = match n.ns {
                parse::HtmlNs::Html => whatwg::DomNs::Html,
                parse::HtmlNs::Svg => whatwg::DomNs::Svg,
                parse::HtmlNs::Mathml => whatwg::DomNs::MathMl,
            };
            let mut text = String::from(n.text.as_str());
            if (n.text_len as usize) > text.len() {
                fetch_full_string(ep, stateless_slice, false, rank, n.text_len, &mut text)?;
            }
            nodes.push(DomNode {
                kind,
                ns,
                flags: n.flags,
                parent: (n.parent != u16::MAX).then_some(n.parent as usize),
                children: Vec::new(),
                tag: String::from(n.tag.as_str()),
                attrs: Vec::with_capacity(n.attr_count as usize),
                text,
            });
        }
        Ok((page.nodes, page.attrs, page.truncated, got))
    }

    #[inline(never)]
    fn fetch_attr_page(
        ep: Endpoint,
        stateless_slice: Option<&[u8]>,
        start: u32,
        nodes: &mut [DomNode],
    ) -> Result<(u32, u32), HtmlIpcError> {
        let reply = match stateless_slice {
            None => parse::html_session_attrs(ep, start),
            Some(page_bytes) => parse::html_attrs(ep, page_bytes, start),
        };
        let page = match reply {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(HtmlIpcError::Malformed),
            Err(_) => return Err(HtmlIpcError::Service),
        };
        let got = page.page.as_slice().len() as u32;
        for (rel, a) in page.page.as_slice().iter().enumerate() {
            let attr_idx = start + rel as u32;
            let mut val = String::from(a.value.as_str());
            if (a.value_len as usize) > val.len() {
                fetch_full_string(ep, stateless_slice, true, attr_idx, a.value_len, &mut val)?;
            }
            if let Some(owner) = nodes.get_mut(a.node as usize) {
                owner.attrs.push(DomAttr {
                    name: String::from(a.name.as_str()),
                    value: val,
                });
            }
        }
        Ok((page.attrs, got))
    }

    #[inline(never)]
    fn fetch_full_string(
        ep: Endpoint,
        stateless_slice: Option<&[u8]>,
        is_attr: bool,
        index: u32,
        expected_len: u32,
        out: &mut String,
    ) -> Result<(), HtmlIpcError> {
        while (out.len() as u32) < expected_len {
            let off = out.len() as u32;
            let reply = match stateless_slice {
                None => parse::html_session_piece(ep, is_attr, index, off),
                Some(page_bytes) => parse::html_piece(ep, page_bytes, is_attr, index, off),
            };
            let piece = match reply {
                Ok(Ok(p)) => p,
                Ok(Err(_)) => return Err(HtmlIpcError::Malformed),
                Err(_) => return Err(HtmlIpcError::Service),
            };
            if piece.piece.as_str().is_empty() {
                break;
            }
            out.push_str(piece.piece.as_str());
        }
        Ok(())
    }

    impl Session {
        /// Parses an HTTP response head AND extracts `Content-Type` `charset` + `Set-Cookie` lines strictly inside
        /// the isolated `parse` process (`MC-11.11`), restarting an idle `--session` helper automatically if needed.
        pub fn head_with_extras(
            &mut self,
            raw_head: &[u8],
        ) -> Result<(Head, Option<String>, Vec<String>), http::Error> {
            let first = match ipc_head_extra(self.endpoint, raw_head, 0) {
                Err(http::Error::Parser) if self.restart_own() => ipc_head_extra(self.endpoint, raw_head, 0)?,
                other => other?,
            };
            let parsed_head = from_response(&first.response).ok_or(http::Error::Head)?;
            let charset = (!first.charset.as_str().is_empty()).then(|| String::from(first.charset.as_str()));
            let mut cookies = Vec::with_capacity(first.cookies as usize);
            if first.cookies > 0 && !first.cookie.as_str().is_empty() {
                cookies.push(String::from(first.cookie.as_str()));
            }
            for idx in 1..first.cookies {
                let next = ipc_head_extra(self.endpoint, raw_head, idx)?;
                if !next.cookie.as_str().is_empty() {
                    cookies.push(String::from(next.cookie.as_str()));
                }
            }
            Ok((parsed_head, charset, cookies))
        }

        /// Runs the WHATWG HTML5 tokenizer and tree builder strictly inside the isolated `parse` process (`MC-11.11`),
        /// returning the constructed `ParsedDom` tree without parsing raw HTML bytes in the caller.
        pub fn parse_html(&mut self, body: &[u8]) -> Result<ParsedDom, HtmlIpcError> {
            if self.pid.is_some() {
                for attempt in 0..2 {
                    match self.parse_html_streaming(body) {
                        Ok(dom) => return Ok(dom),
                        Err(HtmlIpcError::Service) if attempt == 0 && self.restart_own() => continue,
                        Err(e) => return Err(e),
                    }
                }
            }
            self.parse_html_stateless(body)
        }

        fn parse_html_streaming(&self, body: &[u8]) -> Result<ParsedDom, HtmlIpcError> {
            let ep = self.endpoint;
            if body.is_empty() {
                match parse::html_load(ep, true, false, &[]) {
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) => return Err(HtmlIpcError::Malformed),
                    Err(_) => return Err(HtmlIpcError::Service),
                }
            } else {
                let mut off = 0usize;
                while off < body.len() {
                    let end = (off + HTML_CHUNK_MAX).min(body.len());
                    let clear = off == 0;
                    let more = end < body.len();
                    match parse::html_load(ep, clear, more, &body[off..end]) {
                        Ok(Ok(_)) => {}
                        Ok(Err(_)) => return Err(HtmlIpcError::Malformed),
                        Err(_) => return Err(HtmlIpcError::Service),
                    }
                    off = end;
                }
            }
            Self::collect_dom(ep, None, false)
        }

        fn parse_html_stateless(&self, body: &[u8]) -> Result<ParsedDom, HtmlIpcError> {
            let truncated = body.len() > HTML_CHUNK_MAX;
            let slice = &body[..body.len().min(HTML_CHUNK_MAX)];
            Self::collect_dom(self.endpoint, Some(slice), truncated)
        }

        fn collect_dom(
            ep: Endpoint,
            stateless_slice: Option<&[u8]>,
            extra_truncated: bool,
        ) -> Result<ParsedDom, HtmlIpcError> {
            let mut nodes = Vec::new();
            let mut start = 0u32;
            let mut total_attrs;
            let mut truncated = extra_truncated;
            loop {
                let (total_nodes, attrs_cnt, trunc, got) = fetch_node_page(ep, stateless_slice, start, &mut nodes)?;
                total_attrs = attrs_cnt;
                truncated |= trunc;
                start += got;
                if start >= total_nodes || got == 0 {
                    break;
                }
            }
            let mut attr_start = 0u32;
            while attr_start < total_attrs {
                let (reported_attrs, got) = fetch_attr_page(ep, stateless_slice, attr_start, &mut nodes)?;
                if got == 0 || attr_start + got >= reported_attrs {
                    break;
                }
                attr_start += got;
            }
            Ok(ParsedDom::from_flat(nodes, truncated))
        }
    }
}

#[cfg(feature = "alloc")]
pub use html_client::HtmlIpcError;

#[cfg(feature = "alloc")]
mod mail_client {
    use super::*;
    use crate::html::{self, HtmlLink};
    use crate::mail::{ImapEnvelope, ImapResponse, ImapStatus, ImapUntagged};
    use crate::mime::{Address, Attachment, ParsedMessage};
    use alloc::string::String;
    use alloc::vec::Vec;

    const SESSION_CHUNK_MAX: usize = 60_000;
    const PART_READ_CHUNK: usize = 4_000;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum MailIpcError {
        Service,
        Malformed,
    }

    fn conv_addrs(list: &[parse::MimeAddress]) -> Vec<Address> {
        list.iter()
            .map(|a| Address {
                name: String::from(a.name.as_str()),
                email: String::from(a.email.as_str()),
            })
            .collect()
    }

    fn conv_imap_status(st: parse::ImapStatus) -> ImapStatus {
        match st {
            parse::ImapStatus::Ok => ImapStatus::Ok,
            parse::ImapStatus::No => ImapStatus::No,
            parse::ImapStatus::Bad => ImapStatus::Bad,
            parse::ImapStatus::Bye => ImapStatus::Bye,
            parse::ImapStatus::Preauth => ImapStatus::PreAuth,
        }
    }

    #[inline(never)]
    fn fetch_mime_envelope(
        ep: Endpoint,
    ) -> Result<
        (
            Vec<Address>,
            Vec<Address>,
            Vec<Address>,
            Vec<Address>,
            String,
            String,
            String,
            String,
            Vec<String>,
            u16,
        ),
        MailIpcError,
    > {
        let env = match parse::mime_session(ep) {
            Ok(Ok(e)) => e,
            Ok(Err(_)) => return Err(MailIpcError::Malformed),
            Err(_) => return Err(MailIpcError::Service),
        };
        Ok((
            conv_addrs(env.from.as_slice()),
            conv_addrs(env.to.as_slice()),
            conv_addrs(env.cc.as_slice()),
            conv_addrs(env.reply_to.as_slice()),
            String::from(env.subject.as_str()),
            String::from(env.date.as_str()),
            String::from(env.message_id.as_str()),
            String::from(env.in_reply_to.as_str()),
            env.references
                .as_slice()
                .iter()
                .map(|r| String::from(r.as_str()))
                .collect(),
            env.parts,
        ))
    }

    struct ClientPartDesc {
        kind: parse::MimePartKind,
        media_type: String,
        filename: String,
        content_id: Option<String>,
        decoded_len: u32,
    }

    #[inline(never)]
    fn fetch_mime_part_page(
        ep: Endpoint,
        start: u16,
        out: &mut Vec<ClientPartDesc>,
    ) -> Result<(u16, u16), MailIpcError> {
        let page = match parse::mime_parts(ep, start) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(MailIpcError::Malformed),
            Err(_) => return Err(MailIpcError::Service),
        };
        let got = page.page.as_slice().len() as u16;
        for p in page.page.as_slice() {
            let cid = (!p.content_id.as_str().is_empty()).then(|| String::from(p.content_id.as_str()));
            out.push(ClientPartDesc {
                kind: p.kind,
                media_type: String::from(p.media_type.as_str()),
                filename: String::from(p.filename.as_str()),
                content_id: cid,
                decoded_len: p.decoded_len,
            });
        }
        Ok((page.parts, got))
    }

    #[inline(never)]
    fn fetch_mime_part_data(ep: Endpoint, part_idx: u16, expected_len: u32) -> Result<Vec<u8>, MailIpcError> {
        let mut out = Vec::with_capacity(expected_len as usize);
        let mut buf = [0u8; PART_READ_CHUNK];
        while (out.len() as u32) < expected_len {
            let n = match parse::mime_part_bytes(ep, part_idx, out.len() as u32, &mut buf) {
                Ok(Ok(n)) => n,
                Ok(Err(_)) => return Err(MailIpcError::Malformed),
                Err(_) => return Err(MailIpcError::Service),
            };
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        Ok(out)
    }

    #[inline(never)]
    fn fetch_imap_body_data(ep: Endpoint, expected_len: u32) -> Result<Vec<u8>, MailIpcError> {
        let mut out = Vec::with_capacity(expected_len as usize);
        let mut buf = [0u8; PART_READ_CHUNK];
        while (out.len() as u32) < expected_len {
            let n = match parse::imap_body_bytes(ep, out.len() as u32, &mut buf) {
                Ok(Ok(n)) => n,
                Ok(Err(_)) => return Err(MailIpcError::Malformed),
                Err(_) => return Err(MailIpcError::Service),
            };
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        Ok(out)
    }

    #[inline(never)]
    fn fetch_imap_extra_uids(ep: Endpoint, start: u16, uids: &mut Vec<u32>) -> Result<u16, MailIpcError> {
        let page = match parse::imap_search_page(ep, start) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(MailIpcError::Malformed),
            Err(_) => return Err(MailIpcError::Service),
        };
        let got = page.uids.as_slice().len() as u16;
        uids.extend_from_slice(page.uids.as_slice());
        Ok(got)
    }

    #[inline(never)]
    fn fetch_next_imap_response(ep: Endpoint) -> Result<Option<ImapResponse>, MailIpcError> {
        let ev = match parse::imap_next(ep) {
            Ok(Ok(e)) => e,
            Ok(Err(_)) => return Err(MailIpcError::Malformed),
            Err(_) => return Err(MailIpcError::Service),
        };
        let items_vec = |items: &List<Text<48>, 16>| -> Vec<String> {
            items.as_slice().iter().map(|s| String::from(s.as_str())).collect()
        };
        let opt_code = ev.has_code.then(|| String::from(ev.code.as_str()));

        match ev.kind {
            parse::ImapKind::NeedMore => Ok(None),
            parse::ImapKind::Continuation => Ok(Some(ImapResponse::Continuation(String::from(ev.text.as_str())))),
            parse::ImapKind::Tagged => Ok(Some(ImapResponse::Tagged {
                tag: String::from(ev.tag.as_str()),
                status: conv_imap_status(ev.status),
                code: opt_code,
                text: String::from(ev.text.as_str()),
            })),
            parse::ImapKind::Status => Ok(Some(ImapResponse::Untagged(ImapUntagged::Status {
                status: conv_imap_status(ev.status),
                code: opt_code,
                text: String::from(ev.text.as_str()),
            }))),
            parse::ImapKind::Capability => {
                Ok(Some(ImapResponse::Untagged(ImapUntagged::Capability(items_vec(&ev.items)))))
            }
            parse::ImapKind::Exists => Ok(Some(ImapResponse::Untagged(ImapUntagged::Exists(ev.seq)))),
            parse::ImapKind::Recent => Ok(Some(ImapResponse::Untagged(ImapUntagged::Recent(ev.seq)))),
            parse::ImapKind::Expunge => Ok(Some(ImapResponse::Untagged(ImapUntagged::Expunge(ev.seq)))),
            parse::ImapKind::Flags => Ok(Some(ImapResponse::Untagged(ImapUntagged::Flags(items_vec(&ev.items))))),
            parse::ImapKind::List => Ok(Some(ImapResponse::Untagged(ImapUntagged::List {
                flags: items_vec(&ev.items),
                delimiter: ev.has_delimiter.then(|| String::from(ev.delimiter.as_str())),
                mailbox: String::from(ev.mailbox.as_str()),
            }))),
            parse::ImapKind::MailboxStatus => Ok(Some(ImapResponse::Untagged(ImapUntagged::MailboxStatus {
                mailbox: String::from(ev.mailbox.as_str()),
                messages: ev.has_messages.then_some(ev.messages),
                unseen: ev.has_unseen.then_some(ev.unseen),
                uidnext: ev.has_uidnext.then_some(ev.uidnext),
                uidvalidity: ev.has_uidvalidity.then_some(ev.uidvalidity),
            }))),
            parse::ImapKind::Search => {
                let mut uids = Vec::with_capacity(ev.search_total as usize);
                uids.extend_from_slice(ev.search_uids.as_slice());
                while (uids.len() as u16) < ev.search_total {
                    let got = fetch_imap_extra_uids(ep, uids.len() as u16, &mut uids)?;
                    if got == 0 {
                        break;
                    }
                }
                Ok(Some(ImapResponse::Untagged(ImapUntagged::Search(uids))))
            }
            parse::ImapKind::Fetch => {
                let envelope = ev.has_envelope.then(|| ImapEnvelope {
                    date: String::from(ev.env_date.as_str()),
                    subject: String::from(ev.env_subject.as_str()),
                    from: conv_addrs(ev.env_from.as_slice()),
                    sender: conv_addrs(ev.env_sender.as_slice()),
                    reply_to: conv_addrs(ev.env_reply_to.as_slice()),
                    to: conv_addrs(ev.env_to.as_slice()),
                    cc: conv_addrs(ev.env_cc.as_slice()),
                    bcc: conv_addrs(ev.env_bcc.as_slice()),
                    in_reply_to: String::from(ev.env_in_reply_to.as_str()),
                    message_id: String::from(ev.env_message_id.as_str()),
                });
                let body = if ev.has_body {
                    Some(fetch_imap_body_data(ep, ev.body_len)?)
                } else {
                    None
                };
                Ok(Some(ImapResponse::Untagged(ImapUntagged::Fetch {
                    seq: ev.seq,
                    uid: ev.has_uid.then_some(ev.uid),
                    flags: items_vec(&ev.items),
                    rfc822_size: ev.has_rfc822_size.then_some(ev.rfc822_size),
                    envelope,
                    body,
                })))
            }
            parse::ImapKind::Other => {
                Ok(Some(ImapResponse::Untagged(ImapUntagged::Other(String::from(ev.text.as_str())))))
            }
        }
    }

    impl Session {
        /// Clears the IMAP4rev2 framing buffer inside the isolated `parse --session` helper (`parse.wit` 5.3, `MC-11.11`).
        pub fn imap_reset(&mut self) -> Result<(), MailIpcError> {
            for attempt in 0..2 {
                match parse::imap_feed(self.endpoint, true, &[]) {
                    Ok(Ok(_)) => return Ok(()),
                    Ok(Err(_)) => return Err(MailIpcError::Malformed),
                    Err(_) if attempt == 0 && self.restart_own() => continue,
                    Err(_) => return Err(MailIpcError::Service),
                }
            }
            Err(MailIpcError::Service)
        }

        /// Feeds raw IMAP4rev2 server wire bytes into the isolated `parse --session` helper and drains every complete
        /// logical response now available (`parse.wit` 5.3, `MC-11.11`).
        pub fn imap_feed_and_drain(&mut self, chunk: &[u8]) -> Result<Vec<ImapResponse>, MailIpcError> {
            let ep = self.endpoint;
            if chunk.is_empty() {
                match parse::imap_feed(ep, false, &[]) {
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) => return Err(MailIpcError::Malformed),
                    Err(_) => return Err(MailIpcError::Service),
                }
            } else {
                let mut off = 0usize;
                while off < chunk.len() {
                    let end = (off + SESSION_CHUNK_MAX).min(chunk.len());
                    match parse::imap_feed(ep, false, &chunk[off..end]) {
                        Ok(Ok(_)) => {}
                        Ok(Err(_)) => return Err(MailIpcError::Malformed),
                        Err(_) => return Err(MailIpcError::Service),
                    }
                    off = end;
                }
            }
            let mut out = Vec::new();
            while let Some(resp) = fetch_next_imap_response(ep)? {
                out.push(resp);
            }
            Ok(out)
        }

        /// Parses an RFC 5322 / MIME message, decodes its `quoted-printable` / `base64` / charset / `format=flowed` parts,
        /// and reduces any `text/html` parts strictly inside the isolated `parse --session` helper (`parse.wit` 5.3,
        /// `MC-11.11`), preserving zero remote-image fetches and inline real link destinations (`MC-11.5`).
        pub fn parse_mime(&mut self, raw_msg: &[u8]) -> Result<ParsedMessage, MailIpcError> {
            let slice = &raw_msg[..raw_msg.len().min(mail_session_parse::MIME_RAW_MAX)];
            for attempt in 0..2 {
                match self.load_mime_chunks(slice) {
                    Ok(()) => break,
                    Err(MailIpcError::Service) if attempt == 0 && self.restart_own() => continue,
                    Err(e) => return Err(e),
                }
            }
            let ep = self.endpoint;
            let (from, to, cc, reply_to, subject, date, message_id, in_reply_to, references, total_parts) =
                fetch_mime_envelope(ep)?;

            let mut descs = Vec::with_capacity(total_parts as usize);
            let mut start = 0u16;
            while start < total_parts {
                let (reported, got) = fetch_mime_part_page(ep, start, &mut descs)?;
                if got == 0 || start + got >= reported {
                    break;
                }
                start += got;
            }

            let mut plain_parts: Vec<String> = Vec::new();
            let mut html_utf8_parts: Vec<Vec<u8>> = Vec::new();
            let mut attachments: Vec<Attachment> = Vec::new();

            for (idx, desc) in descs.into_iter().enumerate() {
                let bytes = fetch_mime_part_data(ep, idx as u16, desc.decoded_len)?;
                match desc.kind {
                    parse::MimePartKind::TextPlain => {
                        let s = String::from_utf8_lossy(&bytes).into_owned();
                        plain_parts.push(s);
                    }
                    parse::MimePartKind::TextHtml => {
                        html_utf8_parts.push(bytes);
                    }
                    parse::MimePartKind::Attachment => {
                        attachments.push(Attachment {
                            filename: desc.filename,
                            media_type: desc.media_type,
                            content_id: desc.content_id,
                            data: bytes,
                        });
                    }
                }
            }

            // Now tokenize and tree-build every `text/html` part inside the same isolated `parse --session` helper!
            let mut links: Vec<HtmlLink> = Vec::new();
            let mut remote_images_blocked = 0usize;
            let mut html_joined = String::new();
            let had_html = !html_utf8_parts.is_empty();

            for html_bytes in &html_utf8_parts {
                let dom = self.parse_html(html_bytes).map_err(|e| match e {
                    HtmlIpcError::Service => MailIpcError::Service,
                    HtmlIpcError::Malformed => MailIpcError::Malformed,
                })?;
                let reduced = html::reduce_dom_to_text(&dom);
                remote_images_blocked += reduced.remote_images_blocked;
                for l in reduced.links {
                    let next_idx = links.len() + 1;
                    links.push(HtmlLink {
                        index: next_idx,
                        label: l.label,
                        href: l.href,
                    });
                }
                if !reduced.text.is_empty() {
                    if !html_joined.is_empty() {
                        html_joined.push_str("\n\n");
                    }
                    html_joined.push_str(&reduced.text);
                }
            }

            let mut plain_joined = String::new();
            for p in &plain_parts {
                if !p.trim().is_empty() {
                    if !plain_joined.is_empty() {
                        plain_joined.push_str("\n\n");
                    }
                    plain_joined.push_str(p);
                }
            }

            let html_reduced = (!html_joined.is_empty() || had_html).then(|| html_joined.clone());
            let (body_text, body_from_html) = if !plain_joined.is_empty() {
                (plain_joined, false)
            } else if !html_joined.is_empty() {
                (html_joined, true)
            } else {
                (String::new(), had_html)
            };

            Ok(ParsedMessage {
                headers: Vec::new(),
                from,
                to,
                cc,
                reply_to,
                subject,
                date,
                message_id,
                in_reply_to,
                references,
                body_text,
                body_from_html,
                html_reduced,
                links,
                remote_images_blocked,
                attachments,
            })
        }

        fn load_mime_chunks(&self, raw: &[u8]) -> Result<(), MailIpcError> {
            let ep = self.endpoint;
            if raw.is_empty() {
                return match parse::mime_load(ep, true, false, &[]) {
                    Ok(Ok(_)) => Ok(()),
                    Ok(Err(_)) => Err(MailIpcError::Malformed),
                    Err(_) => Err(MailIpcError::Service),
                };
            }
            let mut off = 0usize;
            while off < raw.len() {
                let end = (off + SESSION_CHUNK_MAX).min(raw.len());
                let clear = off == 0;
                let more = end < raw.len();
                match parse::mime_load(ep, clear, more, &raw[off..end]) {
                    Ok(Ok(_)) => {}
                    Ok(Err(_)) => return Err(MailIpcError::Malformed),
                    Err(_) => return Err(MailIpcError::Service),
                }
                off = end;
            }
            Ok(())
        }
    }
}

#[cfg(feature = "alloc")]
pub use mail_client::MailIpcError;
