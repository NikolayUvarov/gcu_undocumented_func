#![no_std]
#![no_main]
// Parser service (109-NET-0008, MC-11.11, Appendix B.6's session parser): bounded bytes from outside in, typed messages
// out (idl/parse.wit), so the program that holds the network and the files does not parse them itself: HTTP response
// heads, release channels, key files (351-UPD-0026) and boot manifests for the updater (351-NET-0011), and a model
// disk's manifest for the importer into the block store (251-STO-0014), any JSON text as its values (750-NET-0021), and
// HTTP request heads for a server (2.1, 110-NET-0070). Holds its own endpoint and the system log, nothing else: no
// files, no network, no spawn, no devices. Each request is parsed on its own and nothing of it is kept; a refusal is
// logged with the client's PID. Started by the loader as a helper with `--session` (109-NET-0010), it serves one
// session's endpoint and holds nothing else, not even the log, and writes nothing: it ends on a message that is not a
// call, or after IDLE_MS without a request. A refusal reaches its client as the answer.
use mind::abi::BootInfo;
use mind::http;
use mind::idl::codec::Text;
use mind::idl::parse::{self, Error};
use mind::json;
use mind::idl::wire;
use mind::ipc::Endpoint;
use mind::release;

const RECEIVED: usize = 9;
const IDLE_MS: u32 = 30_000; // a session's parser left alone this long ends
// A request of up to 60 000 bytes (a model manifest): kept out of the stack.
static mut SCRATCH: [u8; parse::REQUEST_MAX] = [0; parse::REQUEST_MAX];
// A JSON string's decoded bytes, as long as a text holds (100003-NET-0100): kept out of the stack too.
static mut STRING: [u8; json::STRING_MAX] = [0; json::STRING_MAX];
// HTML5 tokenizer + tree builder arena and reply buffers (5.2, 261-NET-0119, 255-COM-0008): all-zero `.bss` (`NOLOAD`),
// kept out of both the disk image and the 64 KiB stack.
static mut HTML_STATE: core::mem::MaybeUninit<mind::parse::html_whatwg::HtmlSessionState> = core::mem::MaybeUninit::zeroed();
static mut HTML_PAGE_OUT: core::mem::MaybeUninit<parse::HtmlPage> = core::mem::MaybeUninit::zeroed();
static mut HTML_ATTR_OUT: core::mem::MaybeUninit<parse::HtmlAttrPage> = core::mem::MaybeUninit::zeroed();
// RFC 5322 / MIME and IMAP4rev2 `--session` state and reply buffers (5.3, 261-NET-0119): all-zero `.bss` (`NOLOAD`).
static mut MAIL_STATE: core::mem::MaybeUninit<mind::parse::mail_session_parse::MailSessionState> = core::mem::MaybeUninit::zeroed();
static mut MIME_ENV_OUT: core::mem::MaybeUninit<parse::MimeEnvelope> = core::mem::MaybeUninit::zeroed();
static mut MIME_PARTS_OUT: core::mem::MaybeUninit<parse::MimePartPage> = core::mem::MaybeUninit::zeroed();
static mut IMAP_EVENT_OUT: core::mem::MaybeUninit<parse::ImapEvent> = core::mem::MaybeUninit::zeroed();
static mut IMAP_UIDS_OUT: core::mem::MaybeUninit<parse::ImapUidPage> = core::mem::MaybeUninit::zeroed();

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let session = mind::process::args_str().split_whitespace().any(|a| a == "--session");
    if !session { mind::println!("[PARSE] READY: HTTP RESPONSE AND REQUEST HEADS, RELEASE CHANNELS, BOOT MANIFESTS, MODEL MANIFESTS, JSON, HTML, MIME, IMAP"); }
    let scratch = unsafe { &mut *core::ptr::addr_of_mut!(SCRATCH) };
    let string = unsafe { &mut *core::ptr::addr_of_mut!(STRING) };
    let html_state = unsafe { (*core::ptr::addr_of_mut!(HTML_STATE)).assume_init_mut() };
    let html_page_out = unsafe { (*core::ptr::addr_of_mut!(HTML_PAGE_OUT)).assume_init_mut() };
    let html_attr_out = unsafe { (*core::ptr::addr_of_mut!(HTML_ATTR_OUT)).assume_init_mut() };
    let mail_state = unsafe { (*core::ptr::addr_of_mut!(MAIL_STATE)).assume_init_mut() };
    let mime_env_out = unsafe { (*core::ptr::addr_of_mut!(MIME_ENV_OUT)).assume_init_mut() };
    let mime_parts_out = unsafe { (*core::ptr::addr_of_mut!(MIME_PARTS_OUT)).assume_init_mut() };
    let imap_event_out = unsafe { (*core::ptr::addr_of_mut!(IMAP_EVENT_OUT)).assume_init_mut() };
    let imap_uids_out = unsafe { (*core::ptr::addr_of_mut!(IMAP_UIDS_OUT)).assume_init_mut() };
    loop {
        // SLOT_INIT is SLOT_SERVICE: a session's endpoint is served the same way.
        let request = if session { Endpoint::SERVICE.recv_timeout(RECEIVED, IDLE_MS) } else { Endpoint::SERVICE.recv(RECEIVED) };
        let Ok(request) = request else { if session { return } else { continue } };
        if !request.is_call { if session { return } else { continue } }
        let _ = match parse::decode(&request, RECEIVED, scratch) {
            Err(reason) => wire::reject(reason),
            Ok((parse::Request::HttpResponse { head }, call)) => {
                let typed = http::parse_head(head).map(|head| mind::parse::to_response(&head)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED AN HTTP HEAD FOR PID {}: MALFORMED ({} BYTES)", request.sender, head.len()); }
                    Error::Malformed
                });
                parse::reply_http_response(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::HttpRequest { head }, call)) => {
                // A refusal is an answer (the server sends its status), not an error: logged as one all the same.
                let parsed = mind::http_serve::parse_request(head);
                if let (Err(bad), false) = (parsed, session) { mind::println!("[PARSE] REFUSED A REQUEST HEAD FOR PID {}: {:?} ({} BYTES)", request.sender, bad, head.len()); }
                parse::reply_http_request(call, Ok(&mind::parse::to_request(&parsed)))
            }
            Ok((parse::Request::Json { text, start }, call)) => {
                // The whole text is read on every page; the values from `start` are kept (750-NET-0021).
                let mut page = parse::JsonPage::default();
                let walked = json::walk_with(text, string, &mut |index, value| {
                    if (index as u32) < start || page.page.as_slice().len() == 16 { return Ok(()); }
                    let kind = match value.kind {
                        json::Kind::Object => parse::JsonKind::Object, json::Kind::Array => parse::JsonKind::Array, json::Kind::String => parse::JsonKind::String,
                        json::Kind::Number => parse::JsonKind::Number, json::Kind::True => parse::JsonKind::True, json::Kind::False => parse::JsonKind::False,
                        json::Kind::Null => parse::JsonKind::Null,
                    };
                    let key = core::str::from_utf8(value.key).ok().and_then(Text::new).ok_or(json::Malformed)?;
                    // A string's first piece, cut where a character ends; `json-text` gives the rest (5.1).
                    let first = if value.kind == json::Kind::String { json::piece(value.text, 0).ok_or(json::Malformed)? } else { value.text };
                    let text = core::str::from_utf8(first).ok().and_then(Text::new).ok_or(json::Malformed)?;
                    page.page.push(parse::JsonValue { kind, parent: value.parent.unwrap_or(u16::MAX), key, text });
                    Ok(())
                });
                let typed = match walked {
                    Ok(values) => { page.values = values as u32; Ok(&page) }
                    Err(_) => {
                        if !session { mind::println!("[PARSE] REFUSED JSON FOR PID {}: MALFORMED OR PAST ITS BOUNDS ({} BYTES)", request.sender, text.len()); }
                        Err(Error::Malformed)
                    }
                };
                parse::reply_json(call, typed)
            }
            Ok((parse::Request::JsonText { text, index, offset }, call)) => {
                // String value `index` read again, and its piece from `offset` (5.1, 100003-NET-0100).
                let mut found = None;
                let walked = json::walk_with(text, string, &mut |at, value| {
                    if u32::from(at) != index { return Ok(()); }
                    if value.kind != json::Kind::String { return Err(json::Malformed); }
                    let piece = json::piece(value.text, offset as usize).ok_or(json::Malformed)?;
                    let piece = core::str::from_utf8(piece).ok().and_then(Text::new).ok_or(json::Malformed)?;
                    found = Some(parse::JsonText { length: value.text.len() as u32, piece });
                    Ok(())
                });
                let typed = match (walked, found.as_ref()) {
                    (Ok(_), Some(text)) => Ok(text),
                    _ => {
                        if !session { mind::println!("[PARSE] REFUSED JSON TEXT {} FROM {} FOR PID {}: NO SUCH STRING, OR MALFORMED ({} BYTES)", index, offset, request.sender, text.len()); }
                        Err(Error::Malformed)
                    }
                };
                parse::reply_json_text(call, typed)
            }
            Ok((parse::Request::Channel { file }, call)) => {
                let typed = release::parse_channel(file).map(|(channel, signed)| mind::parse::channel_record(&channel, &signed)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A CHANNEL FOR PID {}: MALFORMED ({} BYTES)", request.sender, file.len()); }
                    Error::Malformed
                });
                parse::reply_channel(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Keys { file }, call)) => {
                let typed = release::parse_keys(file).map(|(keys, signed)| mind::parse::keys_record(&keys, &signed)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A KEY FILE FOR PID {}: MALFORMED ({} BYTES)", request.sender, file.len()); }
                    Error::Malformed
                });
                parse::reply_keys(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Timestamp { file }, call)) => {
                let typed = release::parse_timestamp(file).map(|(stamp, signed)| mind::parse::timestamp_record(&stamp, &signed)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A TIMESTAMP FOR PID {}: MALFORMED ({} BYTES)", request.sender, file.len()); }
                    Error::Malformed
                });
                parse::reply_timestamp(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Order { file }, call)) => {
                let typed = release::parse_order(file).map(|(order, signed)| mind::parse::order_record(&order, &signed)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A RECOVERY ORDER FOR PID {}: MALFORMED ({} BYTES)", request.sender, file.len()); }
                    Error::Malformed
                });
                parse::reply_order(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Manifest { text, start }, call)) => {
                let typed = release::Manifest::parse(text).map(|manifest| mind::parse::manifest_record(&manifest, start)).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A MANIFEST FOR PID {}: MALFORMED ({} BYTES)", request.sender, text.len()); }
                    Error::Malformed
                });
                parse::reply_manifest(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Model { text, index, start }, call)) => {
                let typed = mind::parse::model_record(text, index, start).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED A MODEL MANIFEST FOR PID {}: MALFORMED OR NO MODEL {} ({} BYTES)", request.sender, index, text.len()); }
                    Error::Malformed
                });
                parse::reply_model(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::HttpResponseExtra { head, index }, call)) => {
                let typed = mind::parse::http_response_extra_record(head, index).map_err(|_| {
                    if !session { mind::println!("[PARSE] REFUSED HTTP HEAD EXTRA FOR PID {}: MALFORMED ({} BYTES)", request.sender, head.len()); }
                    Error::Malformed
                });
                parse::reply_http_response_extra(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::Html { page, start }, call)) => {
                html_state.parse_oneshot(page, false);
                mind::parse::fill_html_page(&html_state.arena, start, html_page_out);
                let reply = parse::reply_html(call, Ok(html_page_out));
                if !session { html_state.arena.reset(); html_state.ready = false; }
                reply
            }
            Ok((parse::Request::HtmlAttrs { page, start }, call)) => {
                html_state.parse_oneshot(page, false);
                mind::parse::fill_html_attr_page(&html_state.arena, start, html_attr_out);
                let reply = parse::reply_html_attrs(call, Ok(html_attr_out));
                if !session { html_state.arena.reset(); html_state.ready = false; }
                reply
            }
            Ok((parse::Request::HtmlPiece { page, is_attr, index, offset }, call)) => {
                html_state.parse_oneshot(page, false);
                let typed = mind::parse::html_piece_record(&html_state.arena, is_attr, index, offset).ok_or_else(|| {
                    if !session { mind::println!("[PARSE] REFUSED HTML PIECE FOR PID {}: OUT OF BOUNDS", request.sender); }
                    Error::Malformed
                });
                let reply = parse::reply_html_piece(call, typed.as_ref().map_err(|e| *e));
                if !session { html_state.arena.reset(); html_state.ready = false; }
                reply
            }
            Ok((parse::Request::HtmlLoad { clear, more, chunk }, call)) => {
                let typed = if !session {
                    mind::println!("[PARSE] REFUSED HTML SESSION LOAD FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    Err(Error::Malformed)
                } else {
                    html_state.feed_chunk(clear, more, chunk).map_err(|_| Error::Malformed)
                };
                parse::reply_html_load(call, typed)
            }
            Ok((parse::Request::HtmlSession { start }, call)) => {
                if !session || !html_state.ready {
                    if !session { mind::println!("[PARSE] REFUSED HTML SESSION READ FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender); }
                    parse::reply_html_session(call, Err(Error::Malformed))
                } else {
                    mind::parse::fill_html_page(&html_state.arena, start, html_page_out);
                    parse::reply_html_session(call, Ok(html_page_out))
                }
            }
            Ok((parse::Request::HtmlSessionAttrs { start }, call)) => {
                if !session || !html_state.ready {
                    if !session { mind::println!("[PARSE] REFUSED HTML SESSION ATTRS FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender); }
                    parse::reply_html_session_attrs(call, Err(Error::Malformed))
                } else {
                    mind::parse::fill_html_attr_page(&html_state.arena, start, html_attr_out);
                    parse::reply_html_session_attrs(call, Ok(html_attr_out))
                }
            }
            Ok((parse::Request::HtmlSessionPiece { is_attr, index, offset }, call)) => {
                let typed = if !session || !html_state.ready {
                    if !session { mind::println!("[PARSE] REFUSED HTML SESSION PIECE FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender); }
                    Err(Error::Malformed)
                } else {
                    mind::parse::html_piece_record(&html_state.arena, is_attr, index, offset).ok_or(Error::Malformed)
                };
                parse::reply_html_session_piece(call, typed.as_ref().map_err(|e| *e))
            }
            Ok((parse::Request::MimeLoad { clear, more, chunk }, call)) => {
                let typed = if !session {
                    mind::println!("[PARSE] REFUSED MIME SESSION LOAD FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    Err(Error::Malformed)
                } else {
                    mail_state.mime_load(clear, more, chunk).map_err(|_| Error::Malformed)
                };
                parse::reply_mime_load(call, typed)
            }
            Ok((parse::Request::MimeSession, call)) => {
                if !session || mail_state.fill_mime_envelope(mime_env_out).is_err() {
                    if !session { mind::println!("[PARSE] REFUSED MIME SESSION READ FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender); }
                    parse::reply_mime_session(call, Err(Error::Malformed))
                } else {
                    parse::reply_mime_session(call, Ok(mime_env_out))
                }
            }
            Ok((parse::Request::MimeParts { start }, call)) => {
                if !session || mail_state.fill_mime_parts(start, mime_parts_out).is_err() {
                    if !session { mind::println!("[PARSE] REFUSED MIME PARTS FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender); }
                    parse::reply_mime_parts(call, Err(Error::Malformed))
                } else {
                    parse::reply_mime_parts(call, Ok(mime_parts_out))
                }
            }
            Ok((parse::Request::MimePartBytes { part, offset }, call)) => {
                if !session {
                    mind::println!("[PARSE] REFUSED MIME PART BYTES FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    parse::reply_mime_part_bytes(call, Err(Error::Malformed))
                } else {
                    match mail_state.mime_part_chunk(part, offset) {
                        Ok(slice) => parse::reply_mime_part_bytes(call, Ok(slice)),
                        Err(_) => parse::reply_mime_part_bytes(call, Err(Error::Malformed)),
                    }
                }
            }
            Ok((parse::Request::ImapFeed { clear, chunk }, call)) => {
                let typed = if !session {
                    mind::println!("[PARSE] REFUSED IMAP FEED FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    Err(Error::Malformed)
                } else {
                    mail_state.imap_feed(clear, chunk).map_err(|_| Error::Malformed)
                };
                parse::reply_imap_feed(call, typed)
            }
            Ok((parse::Request::ImapNext, call)) => {
                if !session {
                    mind::println!("[PARSE] REFUSED IMAP NEXT FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    parse::reply_imap_next(call, Err(Error::Malformed))
                } else if mail_state.imap_next(imap_event_out).is_err() {
                    parse::reply_imap_next(call, Err(Error::Malformed))
                } else {
                    parse::reply_imap_next(call, Ok(imap_event_out))
                }
            }
            Ok((parse::Request::ImapBodyBytes { offset }, call)) => {
                if !session {
                    mind::println!("[PARSE] REFUSED IMAP BODY BYTES FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    parse::reply_imap_body_bytes(call, Err(Error::Malformed))
                } else {
                    match mail_state.imap_body_chunk(offset) {
                        Ok(slice) => parse::reply_imap_body_bytes(call, Ok(slice)),
                        Err(_) => parse::reply_imap_body_bytes(call, Err(Error::Malformed)),
                    }
                }
            }
            Ok((parse::Request::ImapSearchPage { start }, call)) => {
                if !session {
                    mind::println!("[PARSE] REFUSED IMAP SEARCH PAGE FOR PID {}: SHARED SERVICE KEEPS NO STATE", request.sender);
                    parse::reply_imap_search_page(call, Err(Error::Malformed))
                } else {
                    mail_state.fill_imap_search_page(start, imap_uids_out);
                    parse::reply_imap_search_page(call, Ok(imap_uids_out))
                }
            }
        };
    }
}
