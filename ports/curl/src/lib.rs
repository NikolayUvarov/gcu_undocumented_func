#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust libcurl 8.10.1 C ABI (`ports/curl/`, `libcurl.a`)
//! over `ports/posix` sockets, `ports/openssl` TLS 1.3, `ports/zlib` (`gzip`/`deflate`), and
//! `ports/brotli` (`br`) (`650-DEV-0015` & `650-DEV-0016`).

extern crate alloc;

pub mod http_core;

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_double, c_int, c_long, c_short, c_uint, c_ulong, c_void};
use core::ptr;
use core::slice;

use http_core::{
    build_http_request, find_header_end, format_url, lookup_resolve_override,
    parse_response_headers, parse_url, resolve_redirect_url, try_decode_chunked, ContentEncoding,
    HttpCoreError, ParsedUrl, Scheme,
};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(
            ptr: *mut u8,
            old_size: usize,
            align: usize,
            new_size: usize,
        ) -> *mut u8;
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
    fn on_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
        unsafe { abort() }
    }
}

#[repr(C)]
struct SockAddr {
    sa_family: u16,
    sa_data: [u8; 14],
}

#[repr(C)]
struct AddrInfo {
    ai_flags: c_int,
    ai_family: c_int,
    ai_socktype: c_int,
    ai_protocol: c_int,
    ai_addrlen: u32,
    ai_addr: *mut SockAddr,
    ai_canonname: *mut c_char,
    ai_next: *mut AddrInfo,
}

#[repr(C)]
struct TimeVal {
    tv_sec: i64,
    tv_usec: i64,
}

#[repr(C)]
struct TimeSpec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
pub struct PollFd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

#[cfg(target_os = "none")]
mod z_ffi {
    use core::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

    #[repr(C)]
    pub struct ZStream {
        pub next_in: *const u8,
        pub avail_in: c_uint,
        pub total_in: c_ulong,
        pub next_out: *mut u8,
        pub avail_out: c_uint,
        pub total_out: c_ulong,
        pub msg: *const c_char,
        pub state: *mut c_void,
        pub zalloc: Option<unsafe extern "C" fn(*mut c_void, c_uint, c_uint) -> *mut c_void>,
        pub zfree: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        pub opaque: *mut c_void,
        pub data_type: c_int,
        pub adler: c_ulong,
        pub reserved: c_ulong,
    }

    extern "C" {
        pub fn inflateInit2_(
            strm: *mut ZStream,
            window_bits: c_int,
            version: *const c_char,
            stream_size: c_int,
        ) -> c_int;
        pub fn inflate(strm: *mut ZStream, flush: c_int) -> c_int;
        pub fn inflateEnd(strm: *mut ZStream) -> c_int;
    }
}

#[cfg(not(target_os = "none"))]
mod z_ffi {
    pub use super::super::mind_zlib::{inflate, inflateEnd, inflateInit2_, ZStream};
}

use z_ffi::{inflate, inflateEnd, inflateInit2_, ZStream};

#[allow(clashing_extern_declarations)]
extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn fwrite(ptr: *const c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn close(fd: c_int) -> c_int;
    fn socket(domain: c_int, sock_type: c_int, protocol: c_int) -> c_int;
    fn connect(sockfd: c_int, addr: *const SockAddr, addrlen: u32) -> c_int;
    fn send(sockfd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
    fn recv(sockfd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize;
    fn setsockopt(
        sockfd: c_int,
        level: c_int,
        optname: c_int,
        optval: *const c_void,
        optlen: u32,
    ) -> c_int;
    fn getaddrinfo(
        node: *const c_char,
        service: *const c_char,
        hints: *const AddrInfo,
        res: *mut *mut AddrInfo,
    ) -> c_int;
    fn freeaddrinfo(res: *mut AddrInfo);
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn clock_gettime(clk_id: c_int, tp: *mut TimeSpec) -> c_int;

    // `ports/openssl` (`libssl.a` + `libcrypto.a`)
    fn TLS_client_method() -> *const c_void;
    fn SSL_CTX_new(meth: *const c_void) -> *mut c_void;
    fn SSL_CTX_free(ctx: *mut c_void);
    fn SSL_CTX_set_min_proto_version(ctx: *mut c_void, version: c_int) -> c_int;
    fn SSL_CTX_set_verify(ctx: *mut c_void, mode: c_int, cb: *const c_void);
    fn SSL_CTX_load_verify_locations(
        ctx: *mut c_void,
        ca_file: *const c_char,
        ca_path: *const c_char,
    ) -> c_int;
    fn SSL_CTX_set_default_verify_paths(ctx: *mut c_void) -> c_int;
    fn SSL_new(ctx: *mut c_void) -> *mut c_void;
    fn SSL_free(ssl: *mut c_void);
    fn SSL_set_fd(ssl: *mut c_void, fd: c_int) -> c_int;
    fn SSL_set_tlsext_host_name(ssl: *mut c_void, name: *const c_char) -> c_int;
    fn SSL_set1_host(ssl: *mut c_void, hostname: *const c_char) -> c_int;
    fn SSL_connect(ssl: *mut c_void) -> c_int;
    fn SSL_read(ssl: *mut c_void, buf: *mut c_void, num: c_int) -> c_int;
    fn SSL_write(ssl: *mut c_void, buf: *const c_void, num: c_int) -> c_int;
    fn SSL_shutdown(ssl: *mut c_void) -> c_int;
    fn SSL_get_verify_result(ssl: *const c_void) -> c_long;
    fn ERR_get_error() -> c_ulong;
    fn ERR_clear_error();

    // `ports/brotli` (`libbrotlidec.a` + `libbrotlicommon.a`)
    fn BrotliDecoderCreateInstance(
        alloc_cb: *const c_void,
        free_cb: *const c_void,
        opaque: *mut c_void,
    ) -> *mut c_void;
    fn BrotliDecoderDestroyInstance(st: *mut c_void);
    fn BrotliDecoderDecompressStream(
        st: *mut c_void,
        avail_in: *mut usize,
        next_in: *mut *const u8,
        avail_out: *mut usize,
        next_out: *mut *mut u8,
        total_out: *mut usize,
    ) -> c_int;
}

const AF_UNSPEC: c_int = 0;
const SOCK_STREAM: c_int = 1;
const SOL_SOCKET: c_int = 1;
const SO_RCVTIMEO: c_int = 20;
const SO_SNDTIMEO: c_int = 21;
const CLOCK_MONOTONIC: c_int = 1;

const TLS1_3_VERSION: c_int = 0x0304;
const SSL_VERIFY_NONE: c_int = 0x00;
const SSL_VERIFY_PEER: c_int = 0x01;
const X509_V_OK: c_long = 0;
const ERR_CODE_CERT_VERIFY_MASK: c_ulong = 0x0a00_0086;

pub const CURLE_OK: c_int = 0;
pub const CURLE_UNSUPPORTED_PROTOCOL: c_int = 1;
pub const CURLE_FAILED_INIT: c_int = 2;
pub const CURLE_URL_MALFORMAT: c_int = 3;
pub const CURLE_COULDNT_RESOLVE_HOST: c_int = 6;
pub const CURLE_COULDNT_CONNECT: c_int = 7;
pub const CURLE_WEIRD_SERVER_REPLY: c_int = 8;
pub const CURLE_HTTP_RETURNED_ERROR: c_int = 22;
pub const CURLE_WRITE_ERROR: c_int = 23;
pub const CURLE_READ_ERROR: c_int = 26;
pub const CURLE_OUT_OF_MEMORY: c_int = 27;
pub const CURLE_OPERATION_TIMEDOUT: c_int = 28;
pub const CURLE_SSL_CONNECT_ERROR: c_int = 35;
pub const CURLE_BAD_FUNCTION_ARGUMENT: c_int = 43;
pub const CURLE_TOO_MANY_REDIRECTS: c_int = 47;
pub const CURLE_UNKNOWN_OPTION: c_int = 48;
pub const CURLE_GOT_NOTHING: c_int = 52;
pub const CURLE_SEND_ERROR: c_int = 55;
pub const CURLE_RECV_ERROR: c_int = 56;
pub const CURLE_PEER_FAILED_VERIFICATION: c_int = 60;
pub const CURLE_BAD_CONTENT_ENCODING: c_int = 61;

pub const CURLOPT_WRITEDATA: c_int = 10001;
pub const CURLOPT_URL: c_int = 10002;
pub const CURLOPT_PORT: c_int = 3;
pub const CURLOPT_READDATA: c_int = 10009;
pub const CURLOPT_ERRORBUFFER: c_int = 10010;
pub const CURLOPT_WRITEFUNCTION: c_int = 20011;
pub const CURLOPT_READFUNCTION: c_int = 20012;
pub const CURLOPT_TIMEOUT: c_int = 13;
pub const CURLOPT_INFILESIZE: c_int = 14;
pub const CURLOPT_POSTFIELDS: c_int = 10015;
pub const CURLOPT_REFERER: c_int = 10016;
pub const CURLOPT_USERAGENT: c_int = 10018;
pub const CURLOPT_HTTPHEADER: c_int = 10023;
pub const CURLOPT_HEADERDATA: c_int = 10029;
pub const CURLOPT_CUSTOMREQUEST: c_int = 10036;
pub const CURLOPT_VERBOSE: c_int = 41;
pub const CURLOPT_HEADER: c_int = 42;
pub const CURLOPT_NOPROGRESS: c_int = 43;
pub const CURLOPT_NOBODY: c_int = 44;
pub const CURLOPT_FAILONERROR: c_int = 45;
pub const CURLOPT_UPLOAD: c_int = 46;
pub const CURLOPT_POST: c_int = 47;
pub const CURLOPT_FOLLOWLOCATION: c_int = 52;
pub const CURLOPT_POSTFIELDSIZE: c_int = 60;
pub const CURLOPT_SSL_VERIFYPEER: c_int = 64;
pub const CURLOPT_CAINFO: c_int = 10065;
pub const CURLOPT_MAXREDIRS: c_int = 68;
pub const CURLOPT_CONNECTTIMEOUT: c_int = 78;
pub const CURLOPT_HTTPGET: c_int = 80;
pub const CURLOPT_SSL_VERIFYHOST: c_int = 81;
pub const CURLOPT_HEADERFUNCTION: c_int = 20079;
pub const CURLOPT_HTTP_VERSION: c_int = 84;
pub const CURLOPT_NOSIGNAL: c_int = 99;
pub const CURLOPT_ACCEPT_ENCODING: c_int = 10102;
pub const CURLOPT_PRIVATE: c_int = 10103;
pub const CURLOPT_POSTFIELDSIZE_LARGE: c_int = 30120;
pub const CURLOPT_TIMEOUT_MS: c_int = 155;
pub const CURLOPT_CONNECTTIMEOUT_MS: c_int = 156;
pub const CURLOPT_COPYPOSTFIELDS: c_int = 10165;
pub const CURLOPT_RESOLVE: c_int = 10203;

pub const CURLINFO_EFFECTIVE_URL: c_int = 0x10_0001;
pub const CURLINFO_RESPONSE_CODE: c_int = 0x20_0002;
pub const CURLINFO_TOTAL_TIME: c_int = 0x30_0003;
pub const CURLINFO_SIZE_DOWNLOAD_T: c_int = 0x60_0008;
pub const CURLINFO_HEADER_SIZE: c_int = 0x20_000b;
pub const CURLINFO_CONTENT_LENGTH_DOWNLOAD_T: c_int = 0x60_000f;
pub const CURLINFO_CONTENT_TYPE: c_int = 0x10_0012;
pub const CURLINFO_REDIRECT_COUNT: c_int = 0x20_0014;
pub const CURLINFO_PRIVATE: c_int = 0x10_0015;
pub const CURLINFO_REDIRECT_URL: c_int = 0x10_001f;

pub const CURLM_OK: c_int = 0;
pub const CURLM_BAD_HANDLE: c_int = 1;
pub const CURLM_BAD_EASY_HANDLE: c_int = 2;
pub const CURLM_ADDED_ALREADY: c_int = 7;

pub const CURLMSG_DONE: c_int = 1;

pub type CurlWriteCb = unsafe extern "C" fn(*mut c_char, usize, usize, *mut c_void) -> usize;
pub type CurlReadCb = unsafe extern "C" fn(*mut c_char, usize, usize, *mut c_void) -> usize;

#[repr(C)]
pub struct curl_slist {
    pub data: *mut c_char,
    pub next: *mut curl_slist,
}

#[repr(C)]
pub struct curl_version_info_data {
    pub age: c_int,
    pub version: *const c_char,
    pub version_num: c_uint,
    pub host: *const c_char,
    pub features: c_int,
    pub ssl_version: *const c_char,
    pub ssl_version_num: c_long,
    pub libz_version: *const c_char,
    pub protocols: *const *const c_char,
}

unsafe impl Sync for curl_version_info_data {}

static PROTO_HTTP: &[u8] = b"http\0";
static PROTO_HTTPS: &[u8] = b"https\0";

#[repr(transparent)]
struct ProtoList([*const c_char; 3]);
unsafe impl Sync for ProtoList {}

static PROTOCOLS: ProtoList = ProtoList([
    PROTO_HTTP.as_ptr() as *const c_char,
    PROTO_HTTPS.as_ptr() as *const c_char,
    ptr::null(),
]);

static VERSION_INFO: curl_version_info_data = curl_version_info_data {
    age: 10,
    version: b"8.10.1\0".as_ptr() as *const c_char,
    version_num: 0x080a01,
    host: b"mind-core\0".as_ptr() as *const c_char,
    features: (1 << 2) | (1 << 3) | (1 << 23),
    ssl_version: b"OpenSSL/3.3.2\0".as_ptr() as *const c_char,
    ssl_version_num: 0x3030_2000,
    libz_version: b"1.3.1\0".as_ptr() as *const c_char,
    protocols: PROTOCOLS.0.as_ptr(),
};

unsafe fn cstr_to_string(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *p.add(len) != 0 {
        len += 1;
        if len > 1_048_576 {
            return None;
        }
    }
    let bytes = slice::from_raw_parts(p as *const u8, len);
    core::str::from_utf8(bytes).ok().map(|s| s.to_string())
}

unsafe fn slist_to_vec(mut list: *const curl_slist) -> Vec<String> {
    let mut out = Vec::new();
    while !list.is_null() {
        if let Some(s) = cstr_to_string((*list).data) {
            out.push(s);
        }
        list = (*list).next;
    }
    out
}

fn monotonic_seconds() -> f64 {
    let mut ts = TimeSpec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) } == 0 {
        (ts.tv_sec as f64) + (ts.tv_nsec as f64) * 1e-9
    } else {
        0.0
    }
}

#[no_mangle]
pub extern "C" fn curl_global_init(_flags: c_long) -> c_int {
    CURLE_OK
}

#[no_mangle]
pub extern "C" fn curl_global_cleanup() {}

#[no_mangle]
pub extern "C" fn curl_version() -> *mut c_char {
    b"libcurl/8.10.1 OpenSSL/3.3.2 zlib/1.3.1 brotli/1.1.0\0".as_ptr() as *mut c_char
}

#[no_mangle]
pub extern "C" fn curl_version_info(_age: c_int) -> *const curl_version_info_data {
    &VERSION_INFO
}

#[no_mangle]
pub unsafe extern "C" fn curl_slist_append(
    list: *mut curl_slist,
    string: *const c_char,
) -> *mut curl_slist {
    if string.is_null() {
        return list;
    }
    let mut len = 0usize;
    while *string.add(len) != 0 {
        len += 1;
    }
    let str_mem = malloc(len + 1) as *mut c_char;
    if str_mem.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(string, str_mem, len + 1);

    let node = malloc(core::mem::size_of::<curl_slist>()) as *mut curl_slist;
    if node.is_null() {
        free(str_mem as *mut c_void);
        return ptr::null_mut();
    }
    (*node).data = str_mem;
    (*node).next = ptr::null_mut();

    if list.is_null() {
        return node;
    }
    let mut cur = list;
    while !(*cur).next.is_null() {
        cur = (*cur).next;
    }
    (*cur).next = node;
    list
}

#[no_mangle]
pub unsafe extern "C" fn curl_slist_free_all(mut list: *mut curl_slist) {
    while !list.is_null() {
        let next = (*list).next;
        if !(*list).data.is_null() {
            free((*list).data as *mut c_void);
        }
        free(list as *mut c_void);
        list = next;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MethodMode {
    Get,
    Post,
    Head,
    Put,
}

pub struct CurlEasy {
    url: Option<String>,
    port_override: Option<u16>,
    method_mode: MethodMode,
    custom_request: Option<String>,
    follow_location: bool,
    max_redirs: i64,
    fail_on_error: bool,
    include_headers_in_body: bool,
    ssl_verifypeer: bool,
    ssl_verifyhost: bool,
    cainfo: Option<String>,
    user_agent: Option<String>,
    referer: Option<String>,
    accept_encoding: Option<String>,
    http_headers_ptr: *const curl_slist,
    resolve_ptr: *const curl_slist,
    postfields_ptr: *const u8,
    postfieldsize: Option<usize>,
    copied_postfields: Option<Vec<u8>>,
    write_fn: Option<CurlWriteCb>,
    write_data: *mut c_void,
    header_fn: Option<CurlWriteCb>,
    header_data: *mut c_void,
    read_fn: Option<CurlReadCb>,
    read_data: *mut c_void,
    infilesize: Option<usize>,
    timeout_ms: u32,
    connect_timeout_ms: u32,
    error_buffer: *mut c_char,
    private_ptr: *mut c_void,

    // Response state for `curl_easy_getinfo`
    resp_code: c_long,
    effective_url_c: Vec<u8>,
    content_type_c: Vec<u8>,
    has_content_type: bool,
    redirect_url_c: Vec<u8>,
    has_redirect_url: bool,
    redirect_count: c_long,
    header_size_total: c_long,
    download_size: i64,
    content_len_download: i64,
    total_time_sec: c_double,
    in_multi: bool,
}

impl CurlEasy {
    fn new() -> Self {
        Self {
            url: None,
            port_override: None,
            method_mode: MethodMode::Get,
            custom_request: None,
            follow_location: false,
            max_redirs: 30,
            fail_on_error: false,
            include_headers_in_body: false,
            ssl_verifypeer: true,
            ssl_verifyhost: true,
            cainfo: None,
            user_agent: None,
            referer: None,
            accept_encoding: None,
            http_headers_ptr: ptr::null(),
            resolve_ptr: ptr::null(),
            postfields_ptr: ptr::null(),
            postfieldsize: None,
            copied_postfields: None,
            write_fn: None,
            write_data: ptr::null_mut(),
            header_fn: None,
            header_data: ptr::null_mut(),
            read_fn: None,
            read_data: ptr::null_mut(),
            infilesize: None,
            timeout_ms: 30_000,
            connect_timeout_ms: 30_000,
            error_buffer: ptr::null_mut(),
            private_ptr: ptr::null_mut(),
            resp_code: 0,
            effective_url_c: vec![0],
            content_type_c: vec![0],
            has_content_type: false,
            redirect_url_c: vec![0],
            has_redirect_url: false,
            redirect_count: 0,
            header_size_total: 0,
            download_size: 0,
            content_len_download: -1,
            total_time_sec: 0.0,
            in_multi: false,
        }
    }

    unsafe fn set_error(&self, msg: &str) {
        if !self.error_buffer.is_null() {
            let bytes = msg.as_bytes();
            let n = bytes.len().min(255);
            ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, self.error_buffer, n);
            *self.error_buffer.add(n) = 0;
        }
    }
}

#[no_mangle]
pub extern "C" fn curl_easy_init() -> *mut CurlEasy {
    Box::into_raw(Box::new(CurlEasy::new()))
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_cleanup(handle: *mut CurlEasy) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_reset(handle: *mut CurlEasy) {
    if !handle.is_null() {
        let in_multi = (*handle).in_multi;
        *handle = CurlEasy::new();
        (*handle).in_multi = in_multi;
    }
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_duphandle(handle: *mut CurlEasy) -> *mut CurlEasy {
    if handle.is_null() {
        return ptr::null_mut();
    }
    let h = &*handle;
    let dup = CurlEasy {
        url: h.url.clone(),
        port_override: h.port_override,
        method_mode: h.method_mode,
        custom_request: h.custom_request.clone(),
        follow_location: h.follow_location,
        max_redirs: h.max_redirs,
        fail_on_error: h.fail_on_error,
        include_headers_in_body: h.include_headers_in_body,
        ssl_verifypeer: h.ssl_verifypeer,
        ssl_verifyhost: h.ssl_verifyhost,
        cainfo: h.cainfo.clone(),
        user_agent: h.user_agent.clone(),
        referer: h.referer.clone(),
        accept_encoding: h.accept_encoding.clone(),
        http_headers_ptr: h.http_headers_ptr,
        resolve_ptr: h.resolve_ptr,
        postfields_ptr: h.postfields_ptr,
        postfieldsize: h.postfieldsize,
        copied_postfields: h.copied_postfields.clone(),
        write_fn: h.write_fn,
        write_data: h.write_data,
        header_fn: h.header_fn,
        header_data: h.header_data,
        read_fn: h.read_fn,
        read_data: h.read_data,
        infilesize: h.infilesize,
        timeout_ms: h.timeout_ms,
        connect_timeout_ms: h.connect_timeout_ms,
        error_buffer: ptr::null_mut(),
        private_ptr: h.private_ptr,
        resp_code: 0,
        effective_url_c: vec![0],
        content_type_c: vec![0],
        has_content_type: false,
        redirect_url_c: vec![0],
        has_redirect_url: false,
        redirect_count: 0,
        header_size_total: 0,
        download_size: 0,
        content_len_download: -1,
        total_time_sec: 0.0,
        in_multi: false,
    };
    Box::into_raw(Box::new(dup))
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_setopt(
    handle: *mut CurlEasy,
    option: c_int,
    param: usize,
) -> c_int {
    if handle.is_null() {
        return CURLE_BAD_FUNCTION_ARGUMENT;
    }
    let h = &mut *handle;
    match option {
        CURLOPT_URL => {
            h.url = cstr_to_string(param as *const c_char);
            if let Some(ref u) = h.url {
                let mut c = u.as_bytes().to_vec();
                c.push(0);
                h.effective_url_c = c;
            }
        }
        CURLOPT_PORT => {
            let p = param as isize;
            h.port_override = if (1..=65535).contains(&p) {
                Some(p as u16)
            } else {
                None
            };
        }
        CURLOPT_FOLLOWLOCATION => h.follow_location = (param as i32) != 0 || param != 0,
        CURLOPT_MAXREDIRS => {
            h.max_redirs = if param == (u32::MAX as usize) {
                -1
            } else {
                param as isize as i64
            };
        }
        CURLOPT_HTTPGET => {
            if (param as isize) != 0 {
                h.method_mode = MethodMode::Get;
                h.custom_request = None;
            }
        }
        CURLOPT_POST => {
            h.method_mode = if (param as isize) != 0 {
                MethodMode::Post
            } else {
                MethodMode::Get
            };
        }
        CURLOPT_NOBODY => {
            h.method_mode = if (param as isize) != 0 {
                MethodMode::Head
            } else {
                MethodMode::Get
            };
        }
        CURLOPT_UPLOAD => {
            if (param as isize) != 0 {
                h.method_mode = MethodMode::Put;
            }
        }
        CURLOPT_POSTFIELDS => {
            h.postfields_ptr = param as *const u8;
            h.copied_postfields = None;
            if !h.postfields_ptr.is_null() && h.method_mode == MethodMode::Get {
                h.method_mode = MethodMode::Post;
            }
        }
        CURLOPT_COPYPOSTFIELDS => {
            let p = param as *const u8;
            if p.is_null() {
                h.copied_postfields = None;
                h.postfields_ptr = ptr::null();
            } else {
                let len = match h.postfieldsize {
                    Some(sz) => sz,
                    None => {
                        let mut l = 0usize;
                        while *p.add(l) != 0 {
                            l += 1;
                        }
                        l
                    }
                };
                h.copied_postfields = Some(slice::from_raw_parts(p, len).to_vec());
                h.postfields_ptr = ptr::null();
                if h.method_mode == MethodMode::Get {
                    h.method_mode = MethodMode::Post;
                }
            }
        }
        CURLOPT_POSTFIELDSIZE | CURLOPT_POSTFIELDSIZE_LARGE => {
            let sz = if param == (u32::MAX as usize) {
                -1isize
            } else {
                param as isize
            };
            h.postfieldsize = if sz < 0 { None } else { Some(sz as usize) };
        }
        CURLOPT_CUSTOMREQUEST => {
            h.custom_request = cstr_to_string(param as *const c_char);
        }
        CURLOPT_HTTPHEADER => {
            h.http_headers_ptr = param as *const curl_slist;
        }
        CURLOPT_RESOLVE => {
            h.resolve_ptr = param as *const curl_slist;
        }
        CURLOPT_USERAGENT => {
            h.user_agent = cstr_to_string(param as *const c_char);
        }
        CURLOPT_REFERER => {
            h.referer = cstr_to_string(param as *const c_char);
        }
        CURLOPT_ACCEPT_ENCODING => {
            h.accept_encoding = cstr_to_string(param as *const c_char);
        }
        CURLOPT_WRITEFUNCTION => {
            h.write_fn = if param == 0 {
                None
            } else {
                Some(core::mem::transmute::<usize, CurlWriteCb>(param))
            };
        }
        CURLOPT_WRITEDATA => h.write_data = param as *mut c_void,
        CURLOPT_HEADERFUNCTION => {
            h.header_fn = if param == 0 {
                None
            } else {
                Some(core::mem::transmute::<usize, CurlWriteCb>(param))
            };
        }
        CURLOPT_HEADERDATA => h.header_data = param as *mut c_void,
        CURLOPT_READFUNCTION => {
            h.read_fn = if param == 0 {
                None
            } else {
                Some(core::mem::transmute::<usize, CurlReadCb>(param))
            };
        }
        CURLOPT_READDATA => h.read_data = param as *mut c_void,
        CURLOPT_INFILESIZE => {
            let sz = param as isize;
            h.infilesize = if sz < 0 { None } else { Some(sz as usize) };
        }
        CURLOPT_TIMEOUT => {
            let sec = (param as isize).max(0) as u64;
            h.timeout_ms = (sec.saturating_mul(1000)).min(300_000) as u32;
        }
        CURLOPT_TIMEOUT_MS => {
            h.timeout_ms = ((param as isize).max(0) as u32).min(300_000);
        }
        CURLOPT_CONNECTTIMEOUT => {
            let sec = (param as isize).max(0) as u64;
            h.connect_timeout_ms = (sec.saturating_mul(1000)).min(300_000) as u32;
        }
        CURLOPT_CONNECTTIMEOUT_MS => {
            h.connect_timeout_ms = ((param as isize).max(0) as u32).min(300_000);
        }
        CURLOPT_SSL_VERIFYPEER => h.ssl_verifypeer = (param as isize) != 0,
        CURLOPT_SSL_VERIFYHOST => h.ssl_verifyhost = (param as isize) != 0,
        CURLOPT_CAINFO => h.cainfo = cstr_to_string(param as *const c_char),
        CURLOPT_FAILONERROR => h.fail_on_error = (param as isize) != 0,
        CURLOPT_HEADER => h.include_headers_in_body = (param as isize) != 0,
        CURLOPT_ERRORBUFFER => {
            h.error_buffer = param as *mut c_char;
            if !h.error_buffer.is_null() {
                *h.error_buffer = 0;
            }
        }
        CURLOPT_PRIVATE => h.private_ptr = param as *mut c_void,
        CURLOPT_VERBOSE | CURLOPT_NOPROGRESS | CURLOPT_NOSIGNAL | CURLOPT_HTTP_VERSION => {}
        _ => return CURLE_UNKNOWN_OPTION,
    }
    CURLE_OK
}

enum WireConn {
    Plain { fd: c_int },
    Tls { fd: c_int, ctx: *mut c_void, ssl: *mut c_void },
}

impl WireConn {
    unsafe fn send_all(&mut self, data: &[u8]) -> Result<(), c_int> {
        let mut sent = 0usize;
        while sent < data.len() {
            let n = match *self {
                WireConn::Plain { fd } => send(
                    fd,
                    data[sent..].as_ptr() as *const c_void,
                    data.len() - sent,
                    0,
                ),
                WireConn::Tls { ssl, .. } => SSL_write(
                    ssl,
                    data[sent..].as_ptr() as *const c_void,
                    (data.len() - sent).min(16384) as c_int,
                ) as isize,
            };
            if n <= 0 {
                return Err(CURLE_SEND_ERROR);
            }
            sent += n as usize;
        }
        Ok(())
    }

    unsafe fn recv_some(&mut self, buf: &mut [u8]) -> Result<usize, c_int> {
        let n = match *self {
            WireConn::Plain { fd } => recv(fd, buf.as_mut_ptr() as *mut c_void, buf.len(), 0),
            WireConn::Tls { ssl, .. } => {
                SSL_read(ssl, buf.as_mut_ptr() as *mut c_void, buf.len() as c_int) as isize
            }
        };
        if n < 0 {
            Err(CURLE_RECV_ERROR)
        } else {
            Ok(n as usize)
        }
    }
}

impl Drop for WireConn {
    fn drop(&mut self) {
        unsafe {
            match *self {
                WireConn::Plain { fd } => {
                    if fd >= 0 {
                        let _ = close(fd);
                    }
                }
                WireConn::Tls { fd, ctx, ssl } => {
                    if !ssl.is_null() {
                        let _ = SSL_shutdown(ssl);
                        SSL_free(ssl);
                    }
                    if !ctx.is_null() {
                        SSL_CTX_free(ctx);
                    }
                    if fd >= 0 {
                        let _ = close(fd);
                    }
                }
            }
        }
    }
}

unsafe fn open_tcp_socket(connect_host: &str, port: u16, timeout_ms: u32) -> Result<c_int, c_int> {
    let mut node_c = connect_host.as_bytes().to_vec();
    node_c.push(0);
    let port_str = format!("{port}\0");

    let hints = AddrInfo {
        ai_flags: 0,
        ai_family: AF_UNSPEC,
        ai_socktype: SOCK_STREAM,
        ai_protocol: 0,
        ai_addrlen: 0,
        ai_addr: ptr::null_mut(),
        ai_canonname: ptr::null_mut(),
        ai_next: ptr::null_mut(),
    };
    let mut res: *mut AddrInfo = ptr::null_mut();
    if getaddrinfo(
        node_c.as_ptr() as *const c_char,
        port_str.as_ptr() as *const c_char,
        &hints,
        &mut res,
    ) != 0
        || res.is_null()
    {
        return Err(CURLE_COULDNT_RESOLVE_HOST);
    }

    let mut connected_fd = -1;
    let mut cur = res;
    while !cur.is_null() {
        let fd = socket((*cur).ai_family, SOCK_STREAM, (*cur).ai_protocol);
        if fd >= 0 {
            if timeout_ms > 0 {
                let tv = TimeVal {
                    tv_sec: i64::from(timeout_ms / 1000),
                    tv_usec: i64::from(timeout_ms % 1000) * 1000,
                };
                let _ = setsockopt(
                    fd,
                    SOL_SOCKET,
                    SO_RCVTIMEO,
                    &tv as *const TimeVal as *const c_void,
                    core::mem::size_of::<TimeVal>() as u32,
                );
                let _ = setsockopt(
                    fd,
                    SOL_SOCKET,
                    SO_SNDTIMEO,
                    &tv as *const TimeVal as *const c_void,
                    core::mem::size_of::<TimeVal>() as u32,
                );
            }
            if connect(fd, (*cur).ai_addr, (*cur).ai_addrlen) == 0 {
                connected_fd = fd;
                break;
            }
            let _ = close(fd);
        }
        cur = (*cur).ai_next;
    }
    freeaddrinfo(res);

    if connected_fd < 0 {
        Err(CURLE_COULDNT_CONNECT)
    } else {
        Ok(connected_fd)
    }
}

unsafe fn open_wire_conn(
    easy: &CurlEasy,
    url: &ParsedUrl,
    resolve_entries: &[String],
) -> Result<WireConn, (c_int, &'static str)> {
    let connect_host = lookup_resolve_override(resolve_entries, &url.host, url.port)
        .unwrap_or_else(|| url.host.clone());
    let eff_timeout = if easy.timeout_ms > 0 {
        easy.timeout_ms
    } else {
        easy.connect_timeout_ms
    };
    let fd = open_tcp_socket(&connect_host, url.port, eff_timeout).map_err(|e| {
        if e == CURLE_COULDNT_RESOLVE_HOST {
            (e, "Could not resolve host")
        } else {
            (e, "Failed to connect to host")
        }
    })?;

    if url.scheme == Scheme::Http {
        return Ok(WireConn::Plain { fd });
    }

    ERR_clear_error();
    let ctx = SSL_CTX_new(TLS_client_method());
    if ctx.is_null() {
        let _ = close(fd);
        return Err((CURLE_OUT_OF_MEMORY, "Out of memory creating SSL_CTX"));
    }
    let _ = SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION);

    if easy.ssl_verifypeer {
        SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, ptr::null());
        if let Some(ref ca) = easy.cainfo {
            let mut ca_c = ca.as_bytes().to_vec();
            ca_c.push(0);
            if SSL_CTX_load_verify_locations(ctx, ca_c.as_ptr() as *const c_char, ptr::null()) != 1
            {
                SSL_CTX_free(ctx);
                let _ = close(fd);
                return Err((
                    CURLE_PEER_FAILED_VERIFICATION,
                    "Failed loading CA certificate bundle",
                ));
            }
        } else {
            let _ = SSL_CTX_set_default_verify_paths(ctx);
        }
    } else {
        SSL_CTX_set_verify(ctx, SSL_VERIFY_NONE, ptr::null());
    }

    let ssl = SSL_new(ctx);
    if ssl.is_null() {
        SSL_CTX_free(ctx);
        let _ = close(fd);
        return Err((CURLE_OUT_OF_MEMORY, "Out of memory creating SSL session"));
    }
    let _ = SSL_set_fd(ssl, fd);

    let mut host_c = url.host.as_bytes().to_vec();
    host_c.push(0);
    let _ = SSL_set_tlsext_host_name(ssl, host_c.as_ptr() as *const c_char);
    if easy.ssl_verifyhost {
        let _ = SSL_set1_host(ssl, host_c.as_ptr() as *const c_char);
    } else {
        let _ = SSL_set1_host(ssl, ptr::null());
    }

    if SSL_connect(ssl) != 1 {
        let vres = SSL_get_verify_result(ssl);
        let err_q = ERR_get_error();
        SSL_free(ssl);
        SSL_CTX_free(ctx);
        let _ = close(fd);
        if vres != X509_V_OK || err_q == ERR_CODE_CERT_VERIFY_MASK {
            return Err((
                CURLE_PEER_FAILED_VERIFICATION,
                "SSL peer certificate or SSH remote key was not OK",
            ));
        }
        return Err((CURLE_SSL_CONNECT_ERROR, "TLS 1.3 handshake failed"));
    }

    Ok(WireConn::Tls { fd, ctx, ssl })
}

unsafe fn decompress_zlib_any(src: &[u8], window_bits: c_int) -> Result<Vec<u8>, ()> {
    let mut strm = ZStream {
        next_in: src.as_ptr(),
        avail_in: src.len() as c_uint,
        total_in: 0,
        next_out: ptr::null_mut(),
        avail_out: 0,
        total_out: 0,
        msg: ptr::null(),
        state: ptr::null_mut(),
        zalloc: None,
        zfree: None,
        opaque: ptr::null_mut(),
        data_type: 0,
        adler: 0,
        reserved: 0,
    };
    if inflateInit2_(
        &mut strm,
        window_bits,
        b"1.3.1\0".as_ptr() as *const c_char,
        core::mem::size_of::<ZStream>() as c_int,
    ) != 0
    {
        return Err(());
    }
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        strm.next_out = chunk.as_mut_ptr();
        strm.avail_out = chunk.len() as c_uint;
        let rc = inflate(&mut strm, 0);
        let have = chunk.len() - (strm.avail_out as usize);
        if have > 0 {
            out.extend_from_slice(&chunk[..have]);
        }
        if rc == 1 {
            let _ = inflateEnd(&mut strm);
            return Ok(out);
        }
        if rc != 0 || (have == 0 && strm.avail_in == 0) {
            let _ = inflateEnd(&mut strm);
            return Err(());
        }
    }
}

unsafe fn decompress_brotli_stream(src: &[u8]) -> Result<Vec<u8>, ()> {
    let st = BrotliDecoderCreateInstance(ptr::null(), ptr::null(), ptr::null_mut());
    if st.is_null() {
        return Err(());
    }
    let mut avail_in = src.len();
    let mut next_in = src.as_ptr();
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let mut avail_out = chunk.len();
        let mut next_out = chunk.as_mut_ptr();
        let mut total_out = 0usize;
        let rc = BrotliDecoderDecompressStream(
            st,
            &mut avail_in,
            &mut next_in,
            &mut avail_out,
            &mut next_out,
            &mut total_out,
        );
        let have = chunk.len() - avail_out;
        if have > 0 {
            out.extend_from_slice(&chunk[..have]);
        }
        if rc == 1 {
            BrotliDecoderDestroyInstance(st);
            return Ok(out);
        }
        if rc != 3 {
            BrotliDecoderDestroyInstance(st);
            return Err(());
        }
    }
}

unsafe fn deliver_header_line(easy: &CurlEasy, line: &[u8]) -> Result<(), c_int> {
    if let Some(cb) = easy.header_fn {
        let written = cb(
            line.as_ptr() as *mut c_char,
            1,
            line.len(),
            easy.header_data,
        );
        if written != line.len() {
            return Err(CURLE_WRITE_ERROR);
        }
    }
    if easy.include_headers_in_body {
        deliver_body_bytes(easy, line)?;
    }
    Ok(())
}

unsafe fn deliver_body_bytes(easy: &CurlEasy, data: &[u8]) -> Result<(), c_int> {
    if data.is_empty() {
        return Ok(());
    }
    if let Some(cb) = easy.write_fn {
        let mut off = 0usize;
        while off < data.len() {
            let step = (data.len() - off).min(16384);
            let w = cb(
                data[off..].as_ptr() as *mut c_char,
                1,
                step,
                easy.write_data,
            );
            if w != step {
                return Err(CURLE_WRITE_ERROR);
            }
            off += step;
        }
        return Ok(());
    }
    if !easy.write_data.is_null() {
        let w = fwrite(
            data.as_ptr() as *const c_void,
            1,
            data.len(),
            easy.write_data,
        );
        if w != data.len() {
            return Err(CURLE_WRITE_ERROR);
        }
        return Ok(());
    }
    let _ = write(1, data.as_ptr() as *const c_void, data.len());
    Ok(())
}

unsafe fn collect_request_body(easy: &CurlEasy) -> Result<(Vec<u8>, bool), c_int> {
    if let Some(ref copied) = easy.copied_postfields {
        return Ok((copied.clone(), true));
    }
    if !easy.postfields_ptr.is_null() {
        let len = match easy.postfieldsize {
            Some(sz) => sz,
            None => {
                let mut l = 0usize;
                while *easy.postfields_ptr.add(l) != 0 {
                    l += 1;
                }
                l
            }
        };
        let v = slice::from_raw_parts(easy.postfields_ptr, len).to_vec();
        return Ok((v, true));
    }
    if let Some(rcb) = easy.read_fn {
        if easy.method_mode == MethodMode::Post || easy.method_mode == MethodMode::Put {
            let mut body = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let max_ask = match easy.infilesize {
                    Some(lim) => (lim.saturating_sub(body.len())).min(buf.len()),
                    None => buf.len(),
                };
                if max_ask == 0 {
                    break;
                }
                let n = rcb(buf.as_mut_ptr() as *mut c_char, 1, max_ask, easy.read_data);
                if n == 0 {
                    break;
                }
                if n > max_ask {
                    return Err(CURLE_READ_ERROR);
                }
                body.extend_from_slice(&buf[..n]);
            }
            return Ok((body, true));
        }
    }
    Ok((
        Vec::new(),
        easy.method_mode == MethodMode::Post || easy.method_mode == MethodMode::Put,
    ))
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_perform(handle: *mut CurlEasy) -> c_int {
    if handle.is_null() {
        return CURLE_BAD_FUNCTION_ARGUMENT;
    }
    let easy = &mut *handle;
    let t_start = monotonic_seconds();

    easy.resp_code = 0;
    easy.has_content_type = false;
    easy.content_type_c = vec![0];
    easy.has_redirect_url = false;
    easy.redirect_url_c = vec![0];
    easy.redirect_count = 0;
    easy.header_size_total = 0;
    easy.download_size = 0;
    easy.content_len_download = -1;

    let Some(ref raw_url) = easy.url else {
        easy.set_error("No URL set");
        return CURLE_URL_MALFORMAT;
    };

    let mut current_url = match parse_url(raw_url) {
        Ok(mut u) => {
            if let Some(p) = easy.port_override {
                u.port = p;
                u.explicit_port = true;
            }
            u
        }
        Err(HttpCoreError::UnsupportedProtocol) => {
            easy.set_error("Unsupported protocol");
            return CURLE_UNSUPPORTED_PROTOCOL;
        }
        Err(_) => {
            easy.set_error("Malformed URL");
            return CURLE_URL_MALFORMAT;
        }
    };

    let custom_headers = slist_to_vec(easy.http_headers_ptr);
    let resolve_entries = slist_to_vec(easy.resolve_ptr);
    let (mut req_body, mut force_cl) = match collect_request_body(easy) {
        Ok(pair) => pair,
        Err(code) => {
            easy.set_error("Read callback failed");
            return code;
        }
    };

    let mut method = if let Some(ref cr) = easy.custom_request {
        cr.clone()
    } else {
        match easy.method_mode {
            MethodMode::Get => String::from("GET"),
            MethodMode::Post => String::from("POST"),
            MethodMode::Head => String::from("HEAD"),
            MethodMode::Put => String::from("PUT"),
        }
    };

    let mut redirs_done = 0i64;

    loop {
        let mut eff_c = format_url(&current_url).into_bytes();
        eff_c.push(0);
        easy.effective_url_c = eff_c;

        let mut conn = match open_wire_conn(easy, &current_url, &resolve_entries) {
            Ok(c) => c,
            Err((code, msg)) => {
                easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                easy.set_error(msg);
                return code;
            }
        };

        let req_bytes = build_http_request(
            &method,
            &current_url,
            easy.user_agent.as_deref(),
            easy.referer.as_deref(),
            easy.accept_encoding.as_deref(),
            &custom_headers,
            &req_body,
            force_cl,
        );
        if let Err(code) = conn.send_all(&req_bytes) {
            easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
            easy.set_error("Failed sending HTTP request");
            return code;
        }

        // Read response headers (skipping any 1xx interim responses).
        let mut rx_buf = Vec::new();
        let mut scratch = [0u8; 8192];
        let parsed_hdr = loop {
            if let Some((hdr_end, body_start)) = find_header_end(&rx_buf) {
                let hdr = match parse_response_headers(&rx_buf[..hdr_end], body_start) {
                    Ok(h) => h,
                    Err(_) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Malformed HTTP response header");
                        return CURLE_WEIRD_SERVER_REPLY;
                    }
                };
                easy.header_size_total += hdr.header_bytes_len as c_long;
                for line in &hdr.header_lines {
                    if let Err(e) = deliver_header_line(easy, line) {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        return e;
                    }
                }
                rx_buf.drain(..body_start);
                if (100..200).contains(&hdr.status_code) && hdr.status_code != 101 {
                    continue;
                }
                break hdr;
            }
            if rx_buf.len() > 256 * 1024 {
                easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                easy.set_error("HTTP response header exceeded size limit");
                return CURLE_WEIRD_SERVER_REPLY;
            }
            match conn.recv_some(&mut scratch) {
                Ok(0) => {
                    easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                    if rx_buf.is_empty() {
                        easy.set_error("Empty reply from server");
                        return CURLE_GOT_NOTHING;
                    }
                    easy.set_error("Incomplete HTTP response headers");
                    return CURLE_WEIRD_SERVER_REPLY;
                }
                Ok(n) => rx_buf.extend_from_slice(&scratch[..n]),
                Err(code) => {
                    easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                    easy.set_error("Error receiving HTTP headers");
                    return code;
                }
            }
        };

        easy.resp_code = parsed_hdr.status_code as c_long;
        if let Some(ref ct) = parsed_hdr.content_type {
            let mut c = ct.as_bytes().to_vec();
            c.push(0);
            easy.content_type_c = c;
            easy.has_content_type = true;
        }
        if let Some(cl) = parsed_hdr.content_length {
            easy.content_len_download = cl as i64;
        }

        // Read wire body according to HTTP/1.1 framing rules.
        let body_forbidden = method.eq_ignore_ascii_case("HEAD")
            || parsed_hdr.status_code == 204
            || parsed_hdr.status_code == 304;

        let raw_body: Vec<u8> = if body_forbidden {
            Vec::new()
        } else if parsed_hdr.chunked {
            loop {
                match try_decode_chunked(&rx_buf) {
                    Ok(Some((decoded, _consumed))) => break decoded,
                    Ok(None) => {}
                    Err(_) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Malformed HTTP chunked body");
                        return CURLE_WEIRD_SERVER_REPLY;
                    }
                }
                match conn.recv_some(&mut scratch) {
                    Ok(0) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Premature EOF in chunked body");
                        return CURLE_RECV_ERROR;
                    }
                    Ok(n) => rx_buf.extend_from_slice(&scratch[..n]),
                    Err(code) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Receive error in chunked body");
                        return code;
                    }
                }
            }
        } else if let Some(cl) = parsed_hdr.content_length {
            while rx_buf.len() < cl {
                match conn.recv_some(&mut scratch) {
                    Ok(0) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Premature EOF before Content-Length");
                        return CURLE_RECV_ERROR;
                    }
                    Ok(n) => rx_buf.extend_from_slice(&scratch[..n]),
                    Err(code) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Receive error reading body");
                        return code;
                    }
                }
            }
            rx_buf.truncate(cl);
            rx_buf
        } else {
            loop {
                match conn.recv_some(&mut scratch) {
                    Ok(0) => break rx_buf,
                    Ok(n) => rx_buf.extend_from_slice(&scratch[..n]),
                    Err(code) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Receive error reading stream body");
                        return code;
                    }
                }
            }
        };

        drop(conn);

        // Handle 301/302/303/307/308 redirects.
        let is_redir = matches!(parsed_hdr.status_code, 301 | 302 | 303 | 307 | 308);
        if is_redir {
            if let Some(ref loc) = parsed_hdr.location {
                if let Ok(resolved) = resolve_redirect_url(&current_url, loc) {
                    let mut rc_url = format_url(&resolved).into_bytes();
                    rc_url.push(0);
                    easy.redirect_url_c = rc_url;
                    easy.has_redirect_url = true;

                    if easy.follow_location {
                        if easy.max_redirs >= 0 && redirs_done >= easy.max_redirs {
                            easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                            easy.set_error("Maximum redirects followed");
                            return CURLE_TOO_MANY_REDIRECTS;
                        }
                        redirs_done += 1;
                        easy.redirect_count = redirs_done as c_long;
                        if parsed_hdr.status_code == 303
                            || ((parsed_hdr.status_code == 301 || parsed_hdr.status_code == 302)
                                && method.eq_ignore_ascii_case("POST"))
                        {
                            method = String::from("GET");
                            req_body.clear();
                            force_cl = false;
                        }
                        current_url = resolved;
                        continue;
                    }
                }
            }
        }

        if easy.fail_on_error && parsed_hdr.status_code >= 400 {
            easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
            easy.set_error("The requested URL returned error");
            return CURLE_HTTP_RETURNED_ERROR;
        }

        // Automatic `Content-Encoding` decompression when `CURLOPT_ACCEPT_ENCODING` was enabled.
        let final_body = if easy.accept_encoding.is_some() && !raw_body.is_empty() {
            match parsed_hdr.content_encoding {
                ContentEncoding::Identity => raw_body,
                ContentEncoding::Gzip => match decompress_zlib_any(&raw_body, 15 + 32) {
                    Ok(d) => d,
                    Err(()) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Failed decompressing gzip response");
                        return CURLE_BAD_CONTENT_ENCODING;
                    }
                },
                ContentEncoding::Deflate => match decompress_zlib_any(&raw_body, 15)
                    .or_else(|()| decompress_zlib_any(&raw_body, -15))
                {
                    Ok(d) => d,
                    Err(()) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Failed decompressing deflate response");
                        return CURLE_BAD_CONTENT_ENCODING;
                    }
                },
                ContentEncoding::Brotli => match decompress_brotli_stream(&raw_body) {
                    Ok(d) => d,
                    Err(()) => {
                        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                        easy.set_error("Failed decompressing brotli response");
                        return CURLE_BAD_CONTENT_ENCODING;
                    }
                },
                ContentEncoding::Unknown => {
                    easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
                    easy.set_error("Unrecognized Content-Encoding");
                    return CURLE_BAD_CONTENT_ENCODING;
                }
            }
        } else {
            raw_body
        };

        easy.download_size = final_body.len() as i64;
        if let Err(code) = deliver_body_bytes(easy, &final_body) {
            easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
            easy.set_error("Write callback aborted transfer");
            return code;
        }

        easy.total_time_sec = (monotonic_seconds() - t_start).max(0.0);
        return CURLE_OK;
    }
}

#[no_mangle]
pub unsafe extern "C" fn curl_easy_getinfo(
    handle: *mut CurlEasy,
    info: c_int,
    out_param: usize,
) -> c_int {
    if handle.is_null() || out_param == 0 {
        return CURLE_BAD_FUNCTION_ARGUMENT;
    }
    let h = &*handle;
    match info {
        CURLINFO_RESPONSE_CODE => {
            *(out_param as *mut c_long) = h.resp_code;
        }
        CURLINFO_HEADER_SIZE => {
            *(out_param as *mut c_long) = h.header_size_total;
        }
        CURLINFO_REDIRECT_COUNT => {
            *(out_param as *mut c_long) = h.redirect_count;
        }
        CURLINFO_TOTAL_TIME => {
            *(out_param as *mut c_double) = h.total_time_sec;
        }
        CURLINFO_SIZE_DOWNLOAD_T => {
            *(out_param as *mut i64) = h.download_size;
        }
        CURLINFO_CONTENT_LENGTH_DOWNLOAD_T => {
            *(out_param as *mut i64) = h.content_len_download;
        }
        CURLINFO_EFFECTIVE_URL => {
            *(out_param as *mut *const c_char) = h.effective_url_c.as_ptr() as *const c_char;
        }
        CURLINFO_CONTENT_TYPE => {
            *(out_param as *mut *const c_char) = if h.has_content_type {
                h.content_type_c.as_ptr() as *const c_char
            } else {
                ptr::null()
            };
        }
        CURLINFO_REDIRECT_URL => {
            *(out_param as *mut *const c_char) = if h.has_redirect_url {
                h.redirect_url_c.as_ptr() as *const c_char
            } else {
                ptr::null()
            };
        }
        CURLINFO_PRIVATE => {
            *(out_param as *mut *mut c_void) = h.private_ptr;
        }
        _ => return CURLE_UNKNOWN_OPTION,
    }
    CURLE_OK
}

#[no_mangle]
pub extern "C" fn curl_easy_strerror(code: c_int) -> *const c_char {
    let msg: &[u8] = match code {
        CURLE_OK => b"No error\0",
        CURLE_UNSUPPORTED_PROTOCOL => b"Unsupported protocol\0",
        CURLE_FAILED_INIT => b"Failed initialization\0",
        CURLE_URL_MALFORMAT => b"URL using bad/illegal format or missing URL\0",
        CURLE_COULDNT_RESOLVE_HOST => b"Couldn't resolve host name\0",
        CURLE_COULDNT_CONNECT => b"Couldn't connect to server\0",
        CURLE_WEIRD_SERVER_REPLY => b"Weird server reply\0",
        CURLE_HTTP_RETURNED_ERROR => b"HTTP response code said error\0",
        CURLE_WRITE_ERROR => b"Failed writing received data to disk/application\0",
        CURLE_READ_ERROR => b"Failed to open/read local data from file/application\0",
        CURLE_OUT_OF_MEMORY => b"Out of memory\0",
        CURLE_OPERATION_TIMEDOUT => b"Timeout was reached\0",
        CURLE_SSL_CONNECT_ERROR => b"SSL connect error\0",
        CURLE_BAD_FUNCTION_ARGUMENT => b"A libcurl function was given a bad argument\0",
        CURLE_TOO_MANY_REDIRECTS => b"Number of redirects hit maximum amount\0",
        CURLE_UNKNOWN_OPTION => b"An unknown option was passed in to libcurl\0",
        CURLE_GOT_NOTHING => b"Server returned nothing (no headers, no data)\0",
        CURLE_SEND_ERROR => b"Failed sending data to the peer\0",
        CURLE_RECV_ERROR => b"Failure when receiving data from the peer\0",
        CURLE_PEER_FAILED_VERIFICATION => {
            b"SSL peer certificate or SSH remote key was not OK\0"
        }
        CURLE_BAD_CONTENT_ENCODING => b"Unrecognized or bad HTTP Content or Transfer-Encoding\0",
        _ => b"Unknown curl error\0",
    };
    msg.as_ptr() as *const c_char
}

// ============================================================================
// Multi Interface (`<curl/multi.h>`)
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
pub union CurlMsgData {
    pub whatever: *mut c_void,
    pub result: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CURLMsg {
    pub msg: c_int,
    pub easy_handle: *mut CurlEasy,
    pub data: CurlMsgData,
}

#[repr(C)]
pub struct curl_waitfd {
    pub fd: c_int,
    pub events: c_short,
    pub revents: c_short,
}

pub struct CurlMulti {
    pending: Vec<*mut CurlEasy>,
    attached: Vec<*mut CurlEasy>,
    done_msgs: VecDeque<CURLMsg>,
    current_msg: CURLMsg,
}

#[no_mangle]
pub extern "C" fn curl_multi_init() -> *mut CurlMulti {
    Box::into_raw(Box::new(CurlMulti {
        pending: Vec::new(),
        attached: Vec::new(),
        done_msgs: VecDeque::new(),
        current_msg: CURLMsg {
            msg: 0,
            easy_handle: ptr::null_mut(),
            data: CurlMsgData { result: CURLE_OK },
        },
    }))
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_add_handle(
    multi_handle: *mut CurlMulti,
    curl_handle: *mut CurlEasy,
) -> c_int {
    if multi_handle.is_null() {
        return CURLM_BAD_HANDLE;
    }
    if curl_handle.is_null() {
        return CURLM_BAD_EASY_HANDLE;
    }
    let m = &mut *multi_handle;
    if (*curl_handle).in_multi || m.attached.contains(&curl_handle) {
        return CURLM_ADDED_ALREADY;
    }
    (*curl_handle).in_multi = true;
    m.attached.push(curl_handle);
    m.pending.push(curl_handle);
    CURLM_OK
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_remove_handle(
    multi_handle: *mut CurlMulti,
    curl_handle: *mut CurlEasy,
) -> c_int {
    if multi_handle.is_null() {
        return CURLM_BAD_HANDLE;
    }
    if curl_handle.is_null() {
        return CURLM_BAD_EASY_HANDLE;
    }
    let m = &mut *multi_handle;
    m.pending.retain(|&h| h != curl_handle);
    m.attached.retain(|&h| h != curl_handle);
    m.done_msgs.retain(|msg| msg.easy_handle != curl_handle);
    (*curl_handle).in_multi = false;
    CURLM_OK
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_perform(
    multi_handle: *mut CurlMulti,
    running_handles: *mut c_int,
) -> c_int {
    if multi_handle.is_null() {
        return CURLM_BAD_HANDLE;
    }
    let m = &mut *multi_handle;
    let batch: Vec<*mut CurlEasy> = m.pending.drain(..).collect();
    for easy in batch {
        let rc = curl_easy_perform(easy);
        m.done_msgs.push_back(CURLMsg {
            msg: CURLMSG_DONE,
            easy_handle: easy,
            data: CurlMsgData { result: rc },
        });
    }
    if !running_handles.is_null() {
        *running_handles = m.pending.len() as c_int;
    }
    CURLM_OK
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_poll(
    multi_handle: *mut CurlMulti,
    extra_fds: *mut curl_waitfd,
    extra_nfds: c_uint,
    timeout_ms: c_int,
    numfds: *mut c_int,
) -> c_int {
    if multi_handle.is_null() {
        return CURLM_BAD_HANDLE;
    }
    let mut ready = 0;
    if extra_nfds > 0 && !extra_fds.is_null() {
        let mut pfds = Vec::with_capacity(extra_nfds as usize);
        for i in 0..(extra_nfds as usize) {
            let e = &*extra_fds.add(i);
            pfds.push(PollFd {
                fd: e.fd,
                events: e.events,
                revents: 0,
            });
        }
        let rc = poll(pfds.as_mut_ptr(), pfds.len() as c_ulong, timeout_ms.max(0));
        if rc > 0 {
            ready = rc;
            for i in 0..(extra_nfds as usize) {
                (*extra_fds.add(i)).revents = pfds[i].revents;
            }
        }
    }
    if !numfds.is_null() {
        *numfds = ready;
    }
    CURLM_OK
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_wait(
    multi_handle: *mut CurlMulti,
    extra_fds: *mut curl_waitfd,
    extra_nfds: c_uint,
    timeout_ms: c_int,
    numfds: *mut c_int,
) -> c_int {
    curl_multi_poll(multi_handle, extra_fds, extra_nfds, timeout_ms, numfds)
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_info_read(
    multi_handle: *mut CurlMulti,
    msgs_in_queue: *mut c_int,
) -> *mut CURLMsg {
    if multi_handle.is_null() {
        return ptr::null_mut();
    }
    let m = &mut *multi_handle;
    let Some(front) = m.done_msgs.pop_front() else {
        if !msgs_in_queue.is_null() {
            *msgs_in_queue = 0;
        }
        return ptr::null_mut();
    };
    m.current_msg = front;
    if !msgs_in_queue.is_null() {
        *msgs_in_queue = m.done_msgs.len() as c_int;
    }
    &mut m.current_msg
}

#[no_mangle]
pub unsafe extern "C" fn curl_multi_cleanup(multi_handle: *mut CurlMulti) -> c_int {
    if multi_handle.is_null() {
        return CURLM_BAD_HANDLE;
    }
    let m = Box::from_raw(multi_handle);
    for h in m.attached {
        if !h.is_null() {
            (*h).in_multi = false;
        }
    }
    CURLM_OK
}

#[no_mangle]
pub extern "C" fn curl_multi_strerror(code: c_int) -> *const c_char {
    let msg: &[u8] = match code {
        CURLM_OK => b"No error\0",
        CURLM_BAD_HANDLE => b"Invalid multi handle\0",
        CURLM_BAD_EASY_HANDLE => b"Invalid easy handle\0",
        CURLM_ADDED_ALREADY => b"Easy handle already used in multi handle\0",
        _ => b"Multi error\0",
    };
    msg.as_ptr() as *const c_char
}
