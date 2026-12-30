//! Git Smart HTTP protocol v1 and v2 reference advertisement, capability negotiation and `git-upload-pack` framing
//! (shallow depth-N clones and incremental `have`/`want` fetches) (650-DEV-0001).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use crate::pkt::{self, Pkt, Reader, Sideband};
use crate::sha1::ObjectId;

/// Maximum advertised references accepted from a remote repository.
pub const MAX_REFS: usize = 8192;
/// Maximum packfile bytes buffered in memory during a fetch.
pub const MAX_PACK_BYTES: usize = 48 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Pkt(pkt::Error),
    MalformedAdvertisement(&'static str),
    TooManyRefs,
    EmptyRepository,
    RefNotFound(String),
    ShallowNotSupported,
    MalformedUploadResponse(&'static str),
    PackTooLarge(usize),
    MissingPackfile,
}

impl From<pkt::Error> for Error {
    fn from(e: pkt::Error) -> Self {
        Self::Pkt(e)
    }
}

/// One advertised reference (`HEAD`, `refs/heads/main`, `refs/tags/v1.0`, …).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub name: String,
    pub oid: ObjectId,
    pub peeled: Option<ObjectId>,
}

/// Negotiated Smart HTTP protocol version and server capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebandMode {
    None,
    Band,
    Band64k,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub sideband: SidebandMode,
    pub ofs_delta: bool,
    pub shallow: bool,
    pub no_progress: bool,
    pub symref_head: Option<String>,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            sideband: SidebandMode::None,
            ofs_delta: false,
            shallow: false,
            no_progress: false,
            symref_head: None,
        }
    }
}

/// Parsed response from `GET <repo>/info/refs?service=git-upload-pack`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Advertisement {
    V1 { refs: Vec<Ref>, capabilities: Capabilities },
    V2 { capabilities: Capabilities, has_ls_refs: bool, has_fetch: bool },
}

/// Scans a partially received stateful stream buffer (e.g. over SSH `git-upload-pack`) to determine whether a complete
/// flush- or response-end-terminated `pkt-line` section has arrived.
/// Returns `Ok(Some(end_offset))` once the terminating `0000` / `0002` packet is complete, or `Ok(None)` if more bytes
/// must be read from the transport.
pub fn pkt_section_end(buf: &[u8]) -> Result<Option<usize>, Error> {
    let mut at = 0usize;
    let mut saw_service_greeting = false;
    while at < buf.len() {
        if buf.len() - at < 4 {
            return Ok(None);
        }
        let b0 = crate::sha1::hex_nibble(buf[at]).ok_or(Error::Pkt(pkt::Error::BadHex))?;
        let b1 = crate::sha1::hex_nibble(buf[at + 1]).ok_or(Error::Pkt(pkt::Error::BadHex))?;
        let b2 = crate::sha1::hex_nibble(buf[at + 2]).ok_or(Error::Pkt(pkt::Error::BadHex))?;
        let b3 = crate::sha1::hex_nibble(buf[at + 3]).ok_or(Error::Pkt(pkt::Error::BadHex))?;
        let len = ((b0 as usize) << 12) | ((b1 as usize) << 8) | ((b2 as usize) << 4) | (b3 as usize);
        match len {
            0 | 2 => {
                let next = at + 4;
                if len == 0 && saw_service_greeting {
                    saw_service_greeting = false;
                    at = next;
                    continue;
                }
                return Ok(Some(next));
            }
            1 => {
                at += 4;
            }
            3 => return Err(Error::Pkt(pkt::Error::BadLength(3))),
            n if n > pkt::MAX_PKT_LEN => return Err(Error::Pkt(pkt::Error::BadLength(n as u16))),
            n => {
                if buf.len() - at < n {
                    return Ok(None);
                }
                if at == 0 && pkt::trim_lf(&buf[at + 4..at + n]).starts_with(b"# service=") {
                    saw_service_greeting = true;
                }
                at += n;
            }
        }
    }
    Ok(None)
}

/// Parses a Smart HTTP or SSH `git-upload-pack` reference advertisement (protocol v1 or v2).
pub fn parse_advertisement(body: &[u8]) -> Result<Advertisement, Error> {
    let mut reader = Reader::new(body);
    let first = reader.next_pkt()?.ok_or(Error::MalformedAdvertisement("empty advertisement"))?;

    // Standard Smart HTTP begins with `# service=git-upload-pack\n` followed by `0000`.
    // Stateless-rpc test fixtures or direct v2 responses may start directly with `version 2` or the first ref line.
    let first_after_greeting = match first {
        Pkt::Data(line) if pkt::trim_lf(line).starts_with(b"# service=") => {
            if pkt::trim_lf(line) != b"# service=git-upload-pack" {
                return Err(Error::MalformedAdvertisement("unexpected service greeting"));
            }
            match reader.next_pkt()? {
                Some(Pkt::Flush) => reader.next_pkt()?,
                _ => return Err(Error::MalformedAdvertisement("missing flush after service greeting")),
            }
        }
        other => Some(other),
    };

    let Some(pkt) = first_after_greeting else {
        return Err(Error::MalformedAdvertisement("truncated after service greeting"));
    };

    if let Pkt::Data(line) = pkt {
        let trimmed = pkt::trim_lf(line);
        if let Some(msg) = trimmed.strip_prefix(b"ERR ") {
            return Err(Error::Pkt(pkt::Error::Remote(pkt::clean_message(msg))));
        }
        if trimmed == b"version 2" {
            return parse_v2_capabilities(&mut reader);
        }
    }

    parse_v1_refs(pkt, &mut reader)
}

fn parse_v2_capabilities(reader: &mut Reader<'_>) -> Result<Advertisement, Error> {
    let mut caps = Capabilities {
        sideband: SidebandMode::Band64k, // protocol v2 fetch always multiplexes packfile on sideband
        ofs_delta: true,
        shallow: false,
        no_progress: true,
        symref_head: None,
    };
    let mut has_ls_refs = false;
    let mut has_fetch = false;
    while let Some(pkt) = reader.next_pkt()? {
        match pkt {
            Pkt::Flush => break,
            Pkt::Data(raw) => {
                let text = core::str::from_utf8(pkt::trim_lf(raw))
                    .map_err(|_| Error::MalformedAdvertisement("non-UTF-8 v2 capability"))?;
                if text == "ls-refs" || text.starts_with("ls-refs=") {
                    has_ls_refs = true;
                } else if text == "fetch" {
                    has_fetch = true;
                } else if let Some(features) = text.strip_prefix("fetch=") {
                    has_fetch = true;
                    for word in features.split_whitespace() {
                        if word == "shallow" {
                            caps.shallow = true;
                        }
                    }
                } else if let Some(fmt) = text.strip_prefix("object-format=") {
                    if !fmt.split_whitespace().any(|f| f == "sha1") && fmt != "sha1" {
                        return Err(Error::MalformedAdvertisement("server does not offer sha1 object-format"));
                    }
                }
            }
            _ => return Err(Error::MalformedAdvertisement("unexpected delimiter in v2 advertisement")),
        }
    }
    Ok(Advertisement::V2 { capabilities: caps, has_ls_refs, has_fetch })
}

fn parse_v1_caps(cap_bytes: &[u8]) -> Result<Capabilities, Error> {
    let text = core::str::from_utf8(pkt::trim_lf(cap_bytes))
        .map_err(|_| Error::MalformedAdvertisement("non-UTF-8 v1 capabilities"))?;
    let mut caps = Capabilities::default();
    for token in text.split(' ').filter(|s| !s.is_empty()) {
        match token {
            "side-band-64k" => caps.sideband = SidebandMode::Band64k,
            "side-band" if caps.sideband == SidebandMode::None => caps.sideband = SidebandMode::Band,
            "ofs-delta" => caps.ofs_delta = true,
            "shallow" => caps.shallow = true,
            "no-progress" => caps.no_progress = true,
            _ => {
                if let Some(rest) = token.strip_prefix("symref=HEAD:") {
                    caps.symref_head = Some(String::from(rest));
                }
            }
        }
    }
    Ok(caps)
}

fn parse_v1_refs(first: Pkt<'_>, reader: &mut Reader<'_>) -> Result<Advertisement, Error> {
    let mut refs: Vec<Ref> = Vec::new();
    let mut capabilities = Capabilities::default();
    let mut current = Some(first);
    let mut first_line = true;

    while let Some(pkt) = current {
        match pkt {
            Pkt::Flush => break,
            Pkt::Data(raw) => {
                let raw = pkt::trim_lf(raw);
                if let Some(msg) = raw.strip_prefix(b"ERR ") {
                    return Err(Error::Pkt(pkt::Error::Remote(pkt::clean_message(msg))));
                }
                let (ref_part, cap_part) = if first_line {
                    first_line = false;
                    match raw.iter().position(|&b| b == 0) {
                        Some(nul) => (&raw[..nul], Some(&raw[nul + 1..])),
                        None => (raw, None),
                    }
                } else {
                    if raw.contains(&0) {
                        return Err(Error::MalformedAdvertisement("unexpected NUL on secondary ref line"));
                    }
                    (raw, None)
                };
                if let Some(cap_bytes) = cap_part {
                    capabilities = parse_v1_caps(cap_bytes)?;
                }
                let line = core::str::from_utf8(ref_part)
                    .map_err(|_| Error::MalformedAdvertisement("non-UTF-8 ref line"))?;
                let (oid_hex, name) = line.split_once(' ').ok_or(Error::MalformedAdvertisement("missing space in ref line"))?;
                let oid = ObjectId::from_hex(oid_hex).ok_or(Error::MalformedAdvertisement("bad OID in ref line"))?;
                if oid == ObjectId::ZERO && name == "capabilities^{}" {
                    // Empty repository capability announcement.
                } else if let Some(base_name) = name.strip_suffix("^{}") {
                    if let Some(last) = refs.last_mut().filter(|r| r.name == base_name) {
                        last.peeled = Some(oid);
                    }
                } else {
                    if refs.len() >= MAX_REFS {
                        return Err(Error::TooManyRefs);
                    }
                    refs.push(Ref { name: String::from(name), oid, peeled: None });
                }
            }
            _ => return Err(Error::MalformedAdvertisement("unexpected control pkt in v1 refs")),
        }
        current = reader.next_pkt()?;
    }

    Ok(Advertisement::V1 { refs, capabilities })
}

/// Builds a protocol v2 `command=ls-refs` request body.
pub fn build_v2_ls_refs() -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    pkt::encode_line("command=ls-refs", &mut out)?;
    pkt::encode_line("agent=mgit/0.1", &mut out)?;
    pkt::encode_line("object-format=sha1", &mut out)?;
    pkt::encode_delim(&mut out);
    pkt::encode_line("peel", &mut out)?;
    pkt::encode_line("symrefs", &mut out)?;
    pkt::encode_line("ref-prefix HEAD", &mut out)?;
    pkt::encode_line("ref-prefix refs/heads/", &mut out)?;
    pkt::encode_line("ref-prefix refs/tags/", &mut out)?;
    pkt::encode_flush(&mut out);
    Ok(out)
}

/// Parses a protocol v2 `ls-refs` response into `(refs, symref_head)`.
pub fn parse_v2_ls_refs(body: &[u8]) -> Result<(Vec<Ref>, Option<String>), Error> {
    let mut reader = Reader::new(body);
    let mut refs = Vec::new();
    let mut symref_head = None;
    while let Some(pkt) = reader.next_pkt()? {
        match pkt {
            Pkt::Flush | Pkt::ResponseEnd => break,
            Pkt::Data(raw) => {
                let raw = pkt::trim_lf(raw);
                if let Some(msg) = raw.strip_prefix(b"ERR ") {
                    return Err(Error::Pkt(pkt::Error::Remote(pkt::clean_message(msg))));
                }
                let line = core::str::from_utf8(raw).map_err(|_| Error::MalformedAdvertisement("non-UTF-8 v2 ref"))?;
                let mut parts = line.split(' ');
                let oid_hex = parts.next().ok_or(Error::MalformedAdvertisement("empty v2 ref line"))?;
                let name = parts.next().ok_or(Error::MalformedAdvertisement("missing v2 ref name"))?;
                if name == "unborn" {
                    continue;
                }
                let oid = ObjectId::from_hex(oid_hex).ok_or(Error::MalformedAdvertisement("bad OID in v2 ref"))?;
                let mut peeled = None;
                for attr in parts {
                    if let Some(target) = attr.strip_prefix("symref-target:") {
                        if name == "HEAD" {
                            symref_head = Some(String::from(target));
                        }
                    } else if let Some(peel_hex) = attr.strip_prefix("peeled:") {
                        peeled = Some(ObjectId::from_hex(peel_hex).ok_or(Error::MalformedAdvertisement("bad peeled OID"))?);
                    }
                }
                if refs.len() >= MAX_REFS {
                    return Err(Error::TooManyRefs);
                }
                refs.push(Ref { name: String::from(name), oid, peeled });
            }
            Pkt::Delim => return Err(Error::MalformedAdvertisement("unexpected delim in v2 ls-refs")),
        }
    }
    Ok((refs, symref_head))
}

/// Resolves a user-requested branch/tag/OID (or `None` for default `HEAD`) against advertised refs.
/// Returns `(target_commit_or_tag_oid, resolved_ref_name)`.
pub fn select_ref(refs: &[Ref], symref_head: Option<&str>, requested: Option<&str>) -> Result<(ObjectId, String), Error> {
    if refs.is_empty() {
        if let Some(oid) = requested.and_then(ObjectId::from_hex) {
            return Ok((oid, String::from("HEAD")));
        }
        return Err(Error::EmptyRepository);
    }
    match requested {
        None | Some("HEAD") => {
            if let Some(target) = symref_head {
                if let Some(r) = refs.iter().find(|r| r.name == target) {
                    return Ok((r.peeled.unwrap_or(r.oid), r.name.clone()));
                }
            }
            if let Some(head) = refs.iter().find(|r| r.name == "HEAD") {
                return Ok((head.peeled.unwrap_or(head.oid), String::from("HEAD")));
            }
            if let Some(main) = refs.iter().find(|r| r.name == "refs/heads/main" || r.name == "refs/heads/master") {
                return Ok((main.peeled.unwrap_or(main.oid), main.name.clone()));
            }
            let first = &refs[0];
            Ok((first.peeled.unwrap_or(first.oid), first.name.clone()))
        }
        Some(want) => {
            let candidates = [
                String::from(want),
                format!("refs/heads/{}", want),
                format!("refs/tags/{}", want),
            ];
            for cand in &candidates {
                if let Some(r) = refs.iter().find(|r| &r.name == cand) {
                    return Ok((r.peeled.unwrap_or(r.oid), r.name.clone()));
                }
            }
            if let Some(oid) = ObjectId::from_hex(want) {
                return Ok((oid, String::from(want)));
            }
            Err(Error::RefNotFound(String::from(want)))
        }
    }
}

/// Parameters for a `git-upload-pack` fetch request.
pub struct FetchRequest<'a> {
    pub want: ObjectId,
    pub depth: Option<u32>,
    pub existing_shallows: &'a [ObjectId],
    pub haves: &'a [ObjectId],
    pub quiet: bool,
}

/// Builds a protocol v1 `POST git-upload-pack` request body.
pub fn build_v1_upload_request(caps: &Capabilities, req: &FetchRequest<'_>) -> Result<Vec<u8>, Error> {
    if req.depth.is_some() && !caps.shallow {
        return Err(Error::ShallowNotSupported);
    }
    let mut cap_list = Vec::new();
    match caps.sideband {
        SidebandMode::Band64k => cap_list.push("side-band-64k"),
        SidebandMode::Band => cap_list.push("side-band"),
        SidebandMode::None => {}
    }
    if caps.ofs_delta {
        cap_list.push("ofs-delta");
    }
    if caps.shallow && (req.depth.is_some() || !req.existing_shallows.is_empty()) {
        cap_list.push("shallow");
    }
    if caps.no_progress && req.quiet {
        cap_list.push("no-progress");
    }
    cap_list.push("agent=mgit/0.1");

    let mut out = Vec::new();
    let want_line = if cap_list.is_empty() {
        format!("want {}", req.want)
    } else {
        format!("want {} {}", req.want, cap_list.join(" "))
    };
    pkt::encode_line(&want_line, &mut out)?;
    for &oid in req.existing_shallows {
        pkt::encode_line(&format!("shallow {}", oid), &mut out)?;
    }
    if let Some(depth) = req.depth {
        pkt::encode_line(&format!("deepen {}", depth.max(1)), &mut out)?;
    }
    pkt::encode_flush(&mut out);
    for &have in req.haves {
        pkt::encode_line(&format!("have {}", have), &mut out)?;
    }
    pkt::encode_line("done", &mut out)?;
    Ok(out)
}

/// Builds a protocol v2 `POST git-upload-pack` (`command=fetch`) request body.
pub fn build_v2_fetch_request(caps: &Capabilities, req: &FetchRequest<'_>) -> Result<Vec<u8>, Error> {
    if req.depth.is_some() && !caps.shallow {
        return Err(Error::ShallowNotSupported);
    }
    let mut out = Vec::new();
    pkt::encode_line("command=fetch", &mut out)?;
    pkt::encode_line("agent=mgit/0.1", &mut out)?;
    pkt::encode_line("object-format=sha1", &mut out)?;
    pkt::encode_delim(&mut out);
    pkt::encode_line("ofs-delta", &mut out)?;
    if req.quiet {
        pkt::encode_line("no-progress", &mut out)?;
    }
    pkt::encode_line(&format!("want {}", req.want), &mut out)?;
    for &oid in req.existing_shallows {
        pkt::encode_line(&format!("shallow {}", oid), &mut out)?;
    }
    if let Some(depth) = req.depth {
        pkt::encode_line(&format!("deepen {}", depth.max(1)), &mut out)?;
    }
    for &have in req.haves {
        pkt::encode_line(&format!("have {}", have), &mut out)?;
    }
    pkt::encode_line("done", &mut out)?;
    pkt::encode_flush(&mut out);
    Ok(out)
}

/// Extracted `git-upload-pack` result: updated shallow commits and the raw `PACK` stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadPackResult {
    pub shallows: Vec<ObjectId>,
    pub unshallows: Vec<ObjectId>,
    pub packfile: Vec<u8>,
}

/// Parses a protocol v1 `git-upload-pack` response body.
pub fn parse_v1_upload_response(body: &[u8], sideband: SidebandMode) -> Result<UploadPackResult, Error> {
    let mut reader = Reader::new(body);
    let mut shallows = Vec::new();
    let mut unshallows = Vec::new();
    let mut packfile = Vec::new();
    let mut in_pack = false;

    while !reader.is_empty() {
        // Without sideband, raw `PACK` bytes follow immediately after `NAK\n` / `ACK ...\n`.
        if sideband == SidebandMode::None && reader.remaining().starts_with(b"PACK") {
            let rest = reader.remaining();
            if rest.len() > MAX_PACK_BYTES {
                return Err(Error::PackTooLarge(rest.len()));
            }
            packfile.extend_from_slice(rest);
            break;
        }
        let Some(pkt) = reader.next_pkt()? else { break };
        match pkt {
            Pkt::Flush => {
                if in_pack {
                    break;
                }
            }
            Pkt::Data(raw) => {
                if !in_pack {
                    let trimmed = pkt::trim_lf(raw);
                    if let Some(msg) = trimmed.strip_prefix(b"ERR ") {
                        return Err(Error::Pkt(pkt::Error::Remote(pkt::clean_message(msg))));
                    }
                    if let Some(hex) = trimmed.strip_prefix(b"shallow ") {
                        let oid = core::str::from_utf8(hex)
                            .ok()
                            .and_then(ObjectId::from_hex)
                            .ok_or(Error::MalformedUploadResponse("bad shallow OID"))?;
                        shallows.push(oid);
                        continue;
                    }
                    if let Some(hex) = trimmed.strip_prefix(b"unshallow ") {
                        let oid = core::str::from_utf8(hex)
                            .ok()
                            .and_then(ObjectId::from_hex)
                            .ok_or(Error::MalformedUploadResponse("bad unshallow OID"))?;
                        unshallows.push(oid);
                        continue;
                    }
                    if trimmed == b"NAK" || trimmed.starts_with(b"ACK ") {
                        continue;
                    }
                }

                if sideband == SidebandMode::None {
                    return Err(Error::MalformedUploadResponse("unexpected pkt-line without sideband"));
                }
                in_pack = true;
                match pkt::decode_sideband(raw)? {
                    Sideband::Pack(chunk) => {
                        let next_len = packfile.len().saturating_add(chunk.len());
                        if next_len > MAX_PACK_BYTES {
                            return Err(Error::PackTooLarge(next_len));
                        }
                        packfile.extend_from_slice(chunk);
                    }
                    Sideband::Progress(_) => {}
                }
            }
            _ => return Err(Error::MalformedUploadResponse("unexpected delimiter in v1 upload-pack")),
        }
    }

    if packfile.is_empty() {
        return Err(Error::MissingPackfile);
    }
    Ok(UploadPackResult { shallows, unshallows, packfile })
}

/// Parses a protocol v2 `command=fetch` response body (`acknowledgments`, `shallow-info`, `packfile` sections).
pub fn parse_v2_fetch_response(body: &[u8]) -> Result<UploadPackResult, Error> {
    let mut reader = Reader::new(body);
    let mut shallows = Vec::new();
    let mut unshallows = Vec::new();
    let mut packfile = Vec::new();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Section {
        Header,
        Acknowledgments,
        ShallowInfo,
        Packfile,
        Other,
    }
    let mut section = Section::Header;

    while let Some(pkt) = reader.next_pkt()? {
        match pkt {
            Pkt::Flush | Pkt::ResponseEnd => break,
            Pkt::Delim => {
                section = Section::Header;
            }
            Pkt::Data(raw) => {
                if section == Section::Header {
                    let header = pkt::trim_lf(raw);
                    if let Some(msg) = header.strip_prefix(b"ERR ") {
                        return Err(Error::Pkt(pkt::Error::Remote(pkt::clean_message(msg))));
                    }
                    section = match header {
                        b"acknowledgments" => Section::Acknowledgments,
                        b"shallow-info" => Section::ShallowInfo,
                        b"packfile" => Section::Packfile,
                        _ => Section::Other,
                    };
                    continue;
                }
                match section {
                    Section::Acknowledgments | Section::Other => {}
                    Section::ShallowInfo => {
                        let trimmed = pkt::trim_lf(raw);
                        if let Some(hex) = trimmed.strip_prefix(b"shallow ") {
                            let oid = core::str::from_utf8(hex)
                                .ok()
                                .and_then(ObjectId::from_hex)
                                .ok_or(Error::MalformedUploadResponse("bad v2 shallow OID"))?;
                            shallows.push(oid);
                        } else if let Some(hex) = trimmed.strip_prefix(b"unshallow ") {
                            let oid = core::str::from_utf8(hex)
                                .ok()
                                .and_then(ObjectId::from_hex)
                                .ok_or(Error::MalformedUploadResponse("bad v2 unshallow OID"))?;
                            unshallows.push(oid);
                        }
                    }
                    Section::Packfile => match pkt::decode_sideband(raw)? {
                        Sideband::Pack(chunk) => {
                            let next_len = packfile.len().saturating_add(chunk.len());
                            if next_len > MAX_PACK_BYTES {
                                return Err(Error::PackTooLarge(next_len));
                            }
                            packfile.extend_from_slice(chunk);
                        }
                        Sideband::Progress(_) => {}
                    },
                    Section::Header => unreachable!(),
                }
            }
        }
    }

    if packfile.is_empty() {
        return Err(Error::MissingPackfile);
    }
    Ok(UploadPackResult { shallows, unshallows, packfile })
}
