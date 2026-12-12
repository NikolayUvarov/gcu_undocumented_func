#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the Expat 2.6.3 streaming XML C ABI
//! (`ports/expat/`, `libexpat.a`, `<expat.h>`) for MIND Core ports (`650-DEV-0010`).

extern crate alloc;

pub mod xml;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_float, c_int, c_long, c_uchar, c_ulong, c_ulonglong, c_void};
use core::ptr;
use xml::{
    ParseState, XmlCore, XmlEvent, XML_ERROR_ABORTED, XML_ERROR_AMPLIFICATION_LIMIT_BREACH, XML_ERROR_BAD_CHAR_REF,
    XML_ERROR_DUPLICATE_ATTRIBUTE, XML_ERROR_FINISHED, XML_ERROR_INVALID_ARGUMENT, XML_ERROR_INVALID_TOKEN,
    XML_ERROR_JUNK_AFTER_DOC_ELEMENT, XML_ERROR_MISPLACED_XML_PI, XML_ERROR_NONE, XML_ERROR_NOT_SUSPENDED,
    XML_ERROR_NO_ELEMENTS, XML_ERROR_NO_MEMORY, XML_ERROR_PARAM_ENTITY_REF, XML_ERROR_PARTIAL_CHAR,
    XML_ERROR_RECURSIVE_ENTITY_REF, XML_ERROR_RESERVED_NAMESPACE_URI, XML_ERROR_RESERVED_PREFIX_XML,
    XML_ERROR_RESERVED_PREFIX_XMLNS, XML_ERROR_SUSPENDED, XML_ERROR_SYNTAX, XML_ERROR_TAG_MISMATCH,
    XML_ERROR_UNBOUND_PREFIX, XML_ERROR_UNCLOSED_CDATA_SECTION, XML_ERROR_UNCLOSED_TOKEN,
    XML_ERROR_UNDECLARING_PREFIX, XML_ERROR_UNDEFINED_ENTITY, XML_ERROR_UNEXPECTED_STATE, XML_ERROR_UNKNOWN_ENCODING,
    XML_ERROR_XML_DECL,
};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(ptr: *mut u8, old_size: usize, align: usize, new_size: usize) -> *mut u8;
        fn abort() -> !;
    }

    struct PosixSharedHeap;

    unsafe impl GlobalAlloc for PosixSharedHeap {
        #[inline(never)]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc_zeroed(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            __mind_posix_rust_dealloc(ptr, layout.size(), layout.align());
        }

        #[inline(never)]
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size)
        }
    }

    #[global_allocator]
    static ALLOC: PosixSharedHeap = PosixSharedHeap;

    #[panic_handler]
    fn on_panic(_info: &core::panic::PanicInfo) -> ! {
        unsafe { abort() }
    }
}

pub const XML_STATUS_ERROR: c_int = 0;
pub const XML_STATUS_OK: c_int = 1;
pub const XML_STATUS_SUSPENDED: c_int = 2;

pub const XML_TRUE: c_uchar = 1;
pub const XML_FALSE: c_uchar = 0;

pub const XML_INITIALIZED: c_int = 0;
pub const XML_PARSING: c_int = 1;
pub const XML_FINISHED: c_int = 2;
pub const XML_SUSPENDED: c_int = 3;

pub const XML_ERROR_NO_BUFFER: c_int = 42;

const EXPAT_VERSION_CSTR: &[u8] = b"expat_2.6.3\0";

#[repr(C)]
pub struct XML_Expat_Version {
    pub major: c_int,
    pub minor: c_int,
    pub micro: c_int,
}

#[repr(C)]
pub struct XML_ParsingStatus {
    pub parsing: c_int,
    pub finalBuffer: c_uchar,
}

#[repr(C)]
pub struct XML_Memory_Handling_Suite {
    pub malloc_fcn: Option<unsafe extern "C" fn(usize) -> *mut c_void>,
    pub realloc_fcn: Option<unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void>,
    pub free_fcn: Option<unsafe extern "C" fn(*mut c_void)>,
}

pub type XML_StartElementHandler =
    Option<unsafe extern "C" fn(userData: *mut c_void, name: *const c_char, atts: *mut *const c_char)>;
pub type XML_EndElementHandler = Option<unsafe extern "C" fn(userData: *mut c_void, name: *const c_char)>;
pub type XML_CharacterDataHandler =
    Option<unsafe extern "C" fn(userData: *mut c_void, s: *const c_char, len: c_int)>;
pub type XML_ProcessingInstructionHandler =
    Option<unsafe extern "C" fn(userData: *mut c_void, target: *const c_char, data: *const c_char)>;
pub type XML_CommentHandler = Option<unsafe extern "C" fn(userData: *mut c_void, data: *const c_char)>;
pub type XML_StartCdataSectionHandler = Option<unsafe extern "C" fn(userData: *mut c_void)>;
pub type XML_EndCdataSectionHandler = Option<unsafe extern "C" fn(userData: *mut c_void)>;
pub type XML_DefaultHandler = Option<unsafe extern "C" fn(userData: *mut c_void, s: *const c_char, len: c_int)>;
pub type XML_StartNamespaceDeclHandler =
    Option<unsafe extern "C" fn(userData: *mut c_void, prefix: *const c_char, uri: *const c_char)>;
pub type XML_EndNamespaceDeclHandler =
    Option<unsafe extern "C" fn(userData: *mut c_void, prefix: *const c_char)>;
pub type XML_XmlDeclHandler = Option<
    unsafe extern "C" fn(
        userData: *mut c_void,
        version: *const c_char,
        encoding: *const c_char,
        standalone: c_int,
    ),
>;

#[derive(Clone, Copy, Default)]
enum StopSignal {
    #[default]
    None,
    Suspend,
    Abort,
}

/// `user_data` MUST remain at offset 0 so `#define XML_GetUserData(p) (*(void **)(p))` matches upstream Expat.
#[repr(C)]
pub struct XML_ParserStruct {
    pub user_data: *mut c_void,
    core: XmlCore,
    staging_buf: Vec<u8>,
    in_callback: bool,
    stop_signal: StopSignal,

    start_elem: XML_StartElementHandler,
    end_elem: XML_EndElementHandler,
    char_data: XML_CharacterDataHandler,
    proc_inst: XML_ProcessingInstructionHandler,
    comment: XML_CommentHandler,
    start_cdata: XML_StartCdataSectionHandler,
    end_cdata: XML_EndCdataSectionHandler,
    default_handler: XML_DefaultHandler,
    start_ns: XML_StartNamespaceDeclHandler,
    end_ns: XML_EndNamespaceDeclHandler,
    xml_decl: XML_XmlDeclHandler,
}

unsafe fn opt_cstr<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
    }
    core::str::from_utf8(core::slice::from_raw_parts(p as *const u8, len)).ok()
}

fn cstr_vec(s: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() + 1);
    v.extend_from_slice(s.as_bytes());
    v.push(0);
    v
}

unsafe fn create_parser(encoding: *const c_char, ns_sep: Option<u8>) -> *mut XML_ParserStruct {
    let mut core = XmlCore::new(ns_sep);
    if !encoding.is_null() {
        match opt_cstr(encoding) {
            Some(enc) if XmlCore::check_encoding(Some(enc)) => {}
            _ => {
                core.error_code = XML_ERROR_UNKNOWN_ENCODING;
                core.state = ParseState::Failed;
            }
        }
    }
    Box::into_raw(Box::new(XML_ParserStruct {
        user_data: ptr::null_mut(),
        core,
        staging_buf: Vec::new(),
        in_callback: false,
        stop_signal: StopSignal::None,
        start_elem: None,
        end_elem: None,
        char_data: None,
        proc_inst: None,
        comment: None,
        start_cdata: None,
        end_cdata: None,
        default_handler: None,
        start_ns: None,
        end_ns: None,
        xml_decl: None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParserCreate(encoding: *const c_char) -> *mut XML_ParserStruct {
    create_parser(encoding, None)
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParserCreateNS(
    encoding: *const c_char,
    namespaceSeparator: c_char,
) -> *mut XML_ParserStruct {
    create_parser(encoding, Some(namespaceSeparator as u8))
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParserCreate_MM(
    encoding: *const c_char,
    _memsuite: *const XML_Memory_Handling_Suite,
    namespaceSeparator: *const c_char,
) -> *mut XML_ParserStruct {
    let sep = if namespaceSeparator.is_null() { None } else { Some(*namespaceSeparator as u8) };
    create_parser(encoding, sep)
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParserReset(parser: *mut XML_ParserStruct, encoding: *const c_char) -> c_uchar {
    if parser.is_null() {
        return XML_FALSE;
    }
    let p = &mut *parser;
    if p.in_callback {
        return XML_FALSE;
    }
    p.user_data = ptr::null_mut();
    p.core.reset();
    p.staging_buf.clear();
    p.stop_signal = StopSignal::None;
    p.start_elem = None;
    p.end_elem = None;
    p.char_data = None;
    p.proc_inst = None;
    p.comment = None;
    p.start_cdata = None;
    p.end_cdata = None;
    p.default_handler = None;
    p.start_ns = None;
    p.end_ns = None;
    p.xml_decl = None;
    if !encoding.is_null() {
        match opt_cstr(encoding) {
            Some(enc) if XmlCore::check_encoding(Some(enc)) => {}
            _ => {
                p.core.error_code = XML_ERROR_UNKNOWN_ENCODING;
                p.core.state = ParseState::Failed;
            }
        }
    }
    XML_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParserFree(parser: *mut XML_ParserStruct) {
    if !parser.is_null() {
        drop(Box::from_raw(parser));
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetUserData(parser: *mut XML_ParserStruct, userData: *mut c_void) {
    if !parser.is_null() {
        (*parser).user_data = userData;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetUserData(parser: *mut XML_ParserStruct) -> *mut c_void {
    if parser.is_null() {
        ptr::null_mut()
    } else {
        (*parser).user_data
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetElementHandler(
    parser: *mut XML_ParserStruct,
    start: XML_StartElementHandler,
    end: XML_EndElementHandler,
) {
    if !parser.is_null() {
        (*parser).start_elem = start;
        (*parser).end_elem = end;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetStartElementHandler(
    parser: *mut XML_ParserStruct,
    handler: XML_StartElementHandler,
) {
    if !parser.is_null() {
        (*parser).start_elem = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetEndElementHandler(parser: *mut XML_ParserStruct, handler: XML_EndElementHandler) {
    if !parser.is_null() {
        (*parser).end_elem = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetCharacterDataHandler(
    parser: *mut XML_ParserStruct,
    handler: XML_CharacterDataHandler,
) {
    if !parser.is_null() {
        (*parser).char_data = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetProcessingInstructionHandler(
    parser: *mut XML_ParserStruct,
    handler: XML_ProcessingInstructionHandler,
) {
    if !parser.is_null() {
        (*parser).proc_inst = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetCommentHandler(parser: *mut XML_ParserStruct, handler: XML_CommentHandler) {
    if !parser.is_null() {
        (*parser).comment = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetCdataSectionHandler(
    parser: *mut XML_ParserStruct,
    start: XML_StartCdataSectionHandler,
    end: XML_EndCdataSectionHandler,
) {
    if !parser.is_null() {
        (*parser).start_cdata = start;
        (*parser).end_cdata = end;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetStartCdataSectionHandler(
    parser: *mut XML_ParserStruct,
    start: XML_StartCdataSectionHandler,
) {
    if !parser.is_null() {
        (*parser).start_cdata = start;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetEndCdataSectionHandler(
    parser: *mut XML_ParserStruct,
    end: XML_EndCdataSectionHandler,
) {
    if !parser.is_null() {
        (*parser).end_cdata = end;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetDefaultHandler(parser: *mut XML_ParserStruct, handler: XML_DefaultHandler) {
    if !parser.is_null() {
        (*parser).default_handler = handler;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetDefaultHandlerExpand(parser: *mut XML_ParserStruct, handler: XML_DefaultHandler) {
    XML_SetDefaultHandler(parser, handler);
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetNamespaceDeclHandler(
    parser: *mut XML_ParserStruct,
    start: XML_StartNamespaceDeclHandler,
    end: XML_EndNamespaceDeclHandler,
) {
    if !parser.is_null() {
        (*parser).start_ns = start;
        (*parser).end_ns = end;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetStartNamespaceDeclHandler(
    parser: *mut XML_ParserStruct,
    start: XML_StartNamespaceDeclHandler,
) {
    if !parser.is_null() {
        (*parser).start_ns = start;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetEndNamespaceDeclHandler(
    parser: *mut XML_ParserStruct,
    end: XML_EndNamespaceDeclHandler,
) {
    if !parser.is_null() {
        (*parser).end_ns = end;
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetXmlDeclHandler(parser: *mut XML_ParserStruct, handler: XML_XmlDeclHandler) {
    if !parser.is_null() {
        (*parser).xml_decl = handler;
    }
}

unsafe fn drain_events_and_step(p: &mut XML_ParserStruct) -> c_int {
    loop {
        while let Some(ev) = p.core.pending_events.pop_front() {
            let ud = if p.user_data.is_null() { p as *mut XML_ParserStruct as *mut c_void } else { p.user_data };
            p.in_callback = true;
            match ev {
                XmlEvent::XmlDecl { version, encoding, standalone } => {
                    if let Some(cb) = p.xml_decl {
                        let cver = cstr_vec(&version);
                        let cenc = encoding.as_deref().map(cstr_vec);
                        cb(
                            ud,
                            cver.as_ptr() as *const c_char,
                            cenc.as_ref().map_or(ptr::null(), |b| b.as_ptr() as *const c_char),
                            standalone,
                        );
                    }
                }
                XmlEvent::StartNamespace { prefix, uri } => {
                    if let Some(cb) = p.start_ns {
                        let cp = prefix.as_deref().map(cstr_vec);
                        let cu = uri.as_deref().map(cstr_vec);
                        cb(
                            ud,
                            cp.as_ref().map_or(ptr::null(), |b| b.as_ptr() as *const c_char),
                            cu.as_ref().map_or(ptr::null(), |b| b.as_ptr() as *const c_char),
                        );
                    }
                }
                XmlEvent::EndNamespace { prefix } => {
                    if let Some(cb) = p.end_ns {
                        let cp = prefix.as_deref().map(cstr_vec);
                        cb(ud, cp.as_ref().map_or(ptr::null(), |b| b.as_ptr() as *const c_char));
                    }
                }
                XmlEvent::StartElement { name, attrs } => {
                    if let Some(cb) = p.start_elem {
                        let cname = cstr_vec(&name);
                        let mut attr_bufs: Vec<Vec<u8>> = Vec::with_capacity(attrs.len() * 2);
                        for (k, v) in &attrs {
                            attr_bufs.push(cstr_vec(k));
                            attr_bufs.push(cstr_vec(v));
                        }
                        let mut attr_ptrs: Vec<*const c_char> =
                            attr_bufs.iter().map(|b| b.as_ptr() as *const c_char).collect();
                        attr_ptrs.push(ptr::null());
                        cb(ud, cname.as_ptr() as *const c_char, attr_ptrs.as_mut_ptr());
                    }
                }
                XmlEvent::EndElement { name } => {
                    if let Some(cb) = p.end_elem {
                        let cname = cstr_vec(&name);
                        cb(ud, cname.as_ptr() as *const c_char);
                    }
                }
                XmlEvent::CharacterData(text) => {
                    if let Some(cb) = p.char_data {
                        cb(ud, text.as_ptr() as *const c_char, text.len() as c_int);
                    } else if let Some(def) = p.default_handler {
                        def(ud, text.as_ptr() as *const c_char, text.len() as c_int);
                    }
                }
                XmlEvent::Comment(text) => {
                    if let Some(cb) = p.comment {
                        let ct = cstr_vec(&text);
                        cb(ud, ct.as_ptr() as *const c_char);
                    }
                }
                XmlEvent::StartCdata => {
                    if let Some(cb) = p.start_cdata {
                        cb(ud);
                    }
                }
                XmlEvent::EndCdata => {
                    if let Some(cb) = p.end_cdata {
                        cb(ud);
                    }
                }
                XmlEvent::ProcessingInstruction { target, data } => {
                    if let Some(cb) = p.proc_inst {
                        let ct = cstr_vec(&target);
                        let cd = cstr_vec(&data);
                        cb(ud, ct.as_ptr() as *const c_char, cd.as_ptr() as *const c_char);
                    }
                }
                XmlEvent::Default(text) => {
                    if let Some(def) = p.default_handler {
                        def(ud, text.as_ptr() as *const c_char, text.len() as c_int);
                    }
                }
            }
            p.in_callback = false;

            match p.stop_signal {
                StopSignal::None => {}
                StopSignal::Suspend => {
                    p.stop_signal = StopSignal::None;
                    p.core.state = ParseState::Suspended;
                    return XML_STATUS_SUSPENDED;
                }
                StopSignal::Abort => {
                    p.stop_signal = StopSignal::None;
                    p.core.error_code = XML_ERROR_ABORTED;
                    p.core.state = ParseState::Failed;
                    return XML_STATUS_ERROR;
                }
            }
        }

        if let Err(_code) = p.core.tokenize_available() {
            return XML_STATUS_ERROR;
        }
        if p.core.pending_events.is_empty() {
            break;
        }
    }

    if p.core.final_buffer {
        p.core.state = ParseState::Finished;
    }
    XML_STATUS_OK
}

#[no_mangle]
pub unsafe extern "C" fn XML_Parse(
    parser: *mut XML_ParserStruct,
    s: *const c_char,
    len: c_int,
    isFinal: c_int,
) -> c_int {
    if parser.is_null() {
        return XML_STATUS_ERROR;
    }
    let p = &mut *parser;
    if len < 0 || (len > 0 && s.is_null()) {
        p.core.error_code = XML_ERROR_INVALID_ARGUMENT;
        p.core.state = ParseState::Failed;
        return XML_STATUS_ERROR;
    }
    let slice: &[u8] = if len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(s as *const u8, len as usize)
    };
    if p.core.feed_bytes(slice, isFinal != 0).is_err() {
        return XML_STATUS_ERROR;
    }
    drain_events_and_step(p)
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetBuffer(parser: *mut XML_ParserStruct, len: c_int) -> *mut c_void {
    if parser.is_null() {
        return ptr::null_mut();
    }
    let p = &mut *parser;
    if len < 0 {
        p.core.error_code = XML_ERROR_INVALID_ARGUMENT;
        return ptr::null_mut();
    }
    match p.core.state {
        ParseState::Suspended => {
            p.core.error_code = XML_ERROR_SUSPENDED;
            return ptr::null_mut();
        }
        ParseState::Finished => {
            p.core.error_code = XML_ERROR_FINISHED;
            return ptr::null_mut();
        }
        ParseState::Failed => return ptr::null_mut(),
        ParseState::Initialized | ParseState::Parsing => {}
    }
    p.staging_buf = vec![0u8; (len as usize).max(1)];
    p.staging_buf.as_mut_ptr() as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn XML_ParseBuffer(parser: *mut XML_ParserStruct, len: c_int, isFinal: c_int) -> c_int {
    if parser.is_null() {
        return XML_STATUS_ERROR;
    }
    let p = &mut *parser;
    if len < 0 || (len > 0 && (len as usize) > p.staging_buf.len()) {
        p.core.error_code = XML_ERROR_NO_BUFFER;
        p.core.state = ParseState::Failed;
        return XML_STATUS_ERROR;
    }
    let chunk = p.staging_buf[..len as usize].to_vec();
    p.staging_buf.clear();
    if p.core.feed_bytes(&chunk, isFinal != 0).is_err() {
        return XML_STATUS_ERROR;
    }
    drain_events_and_step(p)
}

#[no_mangle]
pub unsafe extern "C" fn XML_StopParser(parser: *mut XML_ParserStruct, resumable: c_uchar) -> c_int {
    if parser.is_null() {
        return XML_STATUS_ERROR;
    }
    let p = &mut *parser;
    match p.core.state {
        ParseState::Suspended => {
            if resumable != 0 {
                p.core.error_code = XML_ERROR_SUSPENDED;
                return XML_STATUS_ERROR;
            }
            p.core.error_code = XML_ERROR_ABORTED;
            p.core.state = ParseState::Failed;
            return XML_STATUS_OK;
        }
        ParseState::Finished => {
            p.core.error_code = XML_ERROR_FINISHED;
            return XML_STATUS_ERROR;
        }
        ParseState::Initialized | ParseState::Failed => {
            p.core.error_code = XML_ERROR_UNEXPECTED_STATE;
            return XML_STATUS_ERROR;
        }
        ParseState::Parsing => {}
    }
    if p.in_callback {
        p.stop_signal = if resumable != 0 { StopSignal::Suspend } else { StopSignal::Abort };
    } else if resumable != 0 {
        p.core.state = ParseState::Suspended;
    } else {
        p.core.error_code = XML_ERROR_ABORTED;
        p.core.state = ParseState::Failed;
    }
    XML_STATUS_OK
}

#[no_mangle]
pub unsafe extern "C" fn XML_ResumeParser(parser: *mut XML_ParserStruct) -> c_int {
    if parser.is_null() {
        return XML_STATUS_ERROR;
    }
    let p = &mut *parser;
    if p.core.state != ParseState::Suspended {
        p.core.error_code = XML_ERROR_NOT_SUSPENDED;
        return XML_STATUS_ERROR;
    }
    p.core.state = ParseState::Parsing;
    drain_events_and_step(p)
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetParsingStatus(parser: *mut XML_ParserStruct, status: *mut XML_ParsingStatus) {
    if parser.is_null() || status.is_null() {
        return;
    }
    let p = &*parser;
    (*status).parsing = match p.core.state {
        ParseState::Initialized => XML_INITIALIZED,
        ParseState::Parsing => XML_PARSING,
        ParseState::Finished | ParseState::Failed => XML_FINISHED,
        ParseState::Suspended => XML_SUSPENDED,
    };
    (*status).finalBuffer = if p.core.final_buffer { XML_TRUE } else { XML_FALSE };
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetErrorCode(parser: *mut XML_ParserStruct) -> c_int {
    if parser.is_null() {
        XML_ERROR_INVALID_ARGUMENT
    } else {
        (*parser).core.error_code
    }
}

#[no_mangle]
pub extern "C" fn XML_ErrorString(code: c_int) -> *const c_char {
    if code == XML_ERROR_NONE {
        return ptr::null();
    }
    let s: &'static [u8] = match code {
        XML_ERROR_NO_MEMORY => b"out of memory\0",
        XML_ERROR_SYNTAX => b"syntax error\0",
        XML_ERROR_NO_ELEMENTS => b"no element found\0",
        XML_ERROR_INVALID_TOKEN => b"not well-formed (invalid token)\0",
        XML_ERROR_UNCLOSED_TOKEN => b"unclosed token\0",
        XML_ERROR_PARTIAL_CHAR => b"partial character\0",
        XML_ERROR_TAG_MISMATCH => b"mismatched tag\0",
        XML_ERROR_DUPLICATE_ATTRIBUTE => b"duplicate attribute\0",
        XML_ERROR_JUNK_AFTER_DOC_ELEMENT => b"junk after document element\0",
        XML_ERROR_PARAM_ENTITY_REF => b"illegal parameter entity reference\0",
        XML_ERROR_UNDEFINED_ENTITY => b"undefined entity\0",
        XML_ERROR_RECURSIVE_ENTITY_REF => b"recursive entity reference\0",
        XML_ERROR_BAD_CHAR_REF => b"reference to invalid character number\0",
        XML_ERROR_MISPLACED_XML_PI => b"XML or text declaration not at start of entity\0",
        XML_ERROR_UNKNOWN_ENCODING => b"unknown encoding\0",
        XML_ERROR_UNCLOSED_CDATA_SECTION => b"unclosed CDATA section\0",
        XML_ERROR_UNEXPECTED_STATE => b"unexpected parser state\0",
        XML_ERROR_UNBOUND_PREFIX => b"unbound prefix\0",
        XML_ERROR_UNDECLARING_PREFIX => b"must not undeclare prefix\0",
        XML_ERROR_XML_DECL => b"XML declaration not well-formed\0",
        XML_ERROR_SUSPENDED => b"parser suspended\0",
        XML_ERROR_NOT_SUSPENDED => b"parser not suspended\0",
        XML_ERROR_ABORTED => b"parsing aborted\0",
        XML_ERROR_FINISHED => b"parsing finished\0",
        XML_ERROR_RESERVED_PREFIX_XML => b"reserved prefix (xml) must not be undeclared or bound to another namespace name\0",
        XML_ERROR_RESERVED_PREFIX_XMLNS => b"reserved prefix (xmlns) must not be declared or undeclared\0",
        XML_ERROR_RESERVED_NAMESPACE_URI => b"prefix must not be bound to one of the reserved namespace names\0",
        XML_ERROR_INVALID_ARGUMENT => b"invalid argument\0",
        XML_ERROR_NO_BUFFER => b"a successful prior call to function XML_GetBuffer is required\0",
        XML_ERROR_AMPLIFICATION_LIMIT_BREACH => b"limit on input amplification factor (from DTD and entities) breached\0",
        _ => b"XML parse error\0",
    };
    s.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetCurrentLineNumber(parser: *mut XML_ParserStruct) -> c_ulong {
    if parser.is_null() {
        0
    } else {
        (*parser).core.line as c_ulong
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetCurrentColumnNumber(parser: *mut XML_ParserStruct) -> c_ulong {
    if parser.is_null() {
        0
    } else {
        (*parser).core.col as c_ulong
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetCurrentByteIndex(parser: *mut XML_ParserStruct) -> c_long {
    if parser.is_null() {
        -1
    } else {
        (*parser).core.byte_index as c_long
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_GetCurrentByteCount(parser: *mut XML_ParserStruct) -> c_int {
    if parser.is_null() {
        0
    } else {
        (*parser).core.last_token_len as c_int
    }
}

#[no_mangle]
pub extern "C" fn XML_ExpatVersion() -> *const c_char {
    EXPAT_VERSION_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn XML_ExpatVersionInfo() -> XML_Expat_Version {
    XML_Expat_Version { major: 2, minor: 6, micro: 3 }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetBillionLaughsAttackProtectionMaximumAmplification(
    parser: *mut XML_ParserStruct,
    maximumAmplificationFactor: c_float,
) -> c_uchar {
    if parser.is_null() {
        return XML_FALSE;
    }
    if (*parser).core.set_max_amplification(maximumAmplificationFactor) {
        XML_TRUE
    } else {
        XML_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn XML_SetBillionLaughsAttackProtectionActivationThreshold(
    parser: *mut XML_ParserStruct,
    activationThresholdBytes: c_ulonglong,
) -> c_uchar {
    if parser.is_null() {
        return XML_FALSE;
    }
    if (*parser).core.set_activation_threshold(activationThresholdBytes) {
        XML_TRUE
    } else {
        XML_FALSE
    }
}
