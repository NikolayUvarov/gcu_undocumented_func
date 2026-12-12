//! HTTP/1.1 connection framing for `tools/msgd` (950-COM-0002): strict request parsing with `Content-Length` bounds,
//! JSON answers, and flushed `text/event-stream` Server-Sent Events.

use std::io::{self, Read, Write};

pub const HEAD_MAX: usize = 16 * 1024;
pub const HEADERS_MAX: usize = 64;
pub const TARGET_MAX: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub close: bool,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn query_param(&self, key: &str) -> Option<&str> {
        for pair in self.query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == key {
                return Some(v);
            }
        }
        None
    }

    pub fn bearer_token(&self) -> Option<&str> {
        let auth = self.header("authorization")?.trim();
        let rest = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer "))?;
        Some(rest.trim())
    }
}

#[derive(Debug)]
pub enum ReadError {
    Closed,
    Bad(u16, &'static str),
    Io(io::Error),
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self { ReadError::Io(e) }
}

pub struct Conn<S: Read + Write> {
    pub stream: S,
    buf: Vec<u8>,
}

impl<S: Read + Write> Conn<S> {
    pub fn new(stream: S) -> Self { Self { stream, buf: Vec::new() } }

    fn fill(&mut self) -> Result<usize, ReadError> {
        let mut chunk = [0u8; 8192];
        let n = self.stream.read(&mut chunk)?;
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(n)
    }

    pub fn read(&mut self, body_max: usize) -> Result<Request, ReadError> {
        let end = loop {
            if let Some(i) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if self.buf.len() > HEAD_MAX {
                return Err(ReadError::Bad(431, "request header over 16 KiB"));
            }
            if self.fill()? == 0 {
                return Err(if self.buf.is_empty() {
                    ReadError::Closed
                } else {
                    ReadError::Bad(400, "connection ended mid-header")
                });
            }
        };
        if end > HEAD_MAX {
            return Err(ReadError::Bad(431, "request header over 16 KiB"));
        }
        let head = std::str::from_utf8(&self.buf[..end])
            .map_err(|_| ReadError::Bad(400, "request header is not UTF-8"))?
            .to_string();
        self.buf.drain(..end + 4);
        let mut lines = head.split("\r\n");
        let line = lines.next().unwrap_or("");
        let mut parts = line.split(' ');
        let (Some(method), Some(target), Some(version), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
            return Err(ReadError::Bad(400, "malformed request line"));
        };
        let close_by_version = match version {
            "HTTP/1.1" => false,
            "HTTP/1.0" => true,
            _ => return Err(ReadError::Bad(505, "HTTP/1.1 only")),
        };
        if !matches!(method, "GET" | "POST" | "PUT" | "DELETE") {
            return Err(ReadError::Bad(405, "GET, POST, PUT or DELETE only"));
        }
        if !target.starts_with('/') || target.len() > TARGET_MAX || target.bytes().any(|b| !(0x21..0x7f).contains(&b)) {
            return Err(ReadError::Bad(400, "target must be printable ASCII starting with '/'"));
        }
        let mut headers = Vec::new();
        for l in lines {
            if l.starts_with(' ') || l.starts_with('\t') {
                return Err(ReadError::Bad(400, "folded headers are not supported"));
            }
            let (k, v) = l.split_once(':').ok_or(ReadError::Bad(400, "header missing ':'"))?;
            if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)) {
                return Err(ReadError::Bad(400, "invalid header name"));
            }
            headers.push((k.to_string(), v.trim().to_string()));
            if headers.len() > HEADERS_MAX {
                return Err(ReadError::Bad(431, "over 64 headers"));
            }
        }
        let find = |name: &str| {
            headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
                .collect::<Vec<_>>()
        };
        if !find("transfer-encoding").is_empty() {
            return Err(ReadError::Bad(501, "request body requires Content-Length"));
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let lengths = find("content-length");
        let length = match lengths.as_slice() {
            [] if matches!(method, "POST" | "PUT") => {
                return Err(ReadError::Bad(411, "POST and PUT require Content-Length"))
            }
            [] => 0,
            [one] if !one.is_empty() && one.len() <= 10 && one.bytes().all(|b| b.is_ascii_digit()) => {
                one.parse::<usize>().map_err(|_| ReadError::Bad(400, "invalid Content-Length"))?
            }
            _ => return Err(ReadError::Bad(400, "single digits Content-Length required")),
        };
        let is_blob_put = method == "PUT" && path.starts_with("/mmp/2/blobs/");
        let effective_max = if is_blob_put {
            mmp::MAX_FILE_CIPHER_BYTES
        } else {
            body_max
        };
        if length > effective_max {
            return Err(if is_blob_put {
                ReadError::Bad(413, "file exceeds 262144-byte (256 KiB) limit")
            } else {
                ReadError::Bad(413, "request body exceeds route bound")
            });
        }
        let close = close_by_version || find("connection").iter().any(|v| v.eq_ignore_ascii_case("close"));
        while self.buf.len() < length {
            if self.fill()? == 0 {
                return Err(ReadError::Bad(400, "connection ended mid-body"));
            }
        }
        let body: Vec<u8> = self.buf.drain(..length).collect();
        Ok(Request {
            method: method.into(),
            target: target.into(),
            path: path.into(),
            query: query.into(),
            headers,
            body,
            close,
        })
    }

    pub fn write_response(&mut self, resp: &Response, close: bool) -> io::Result<()> {
        let mut head = format!("HTTP/1.1 {} {}\r\n", resp.status, reason(resp.status));
        for (k, v) in &resp.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str(&format!("Content-Length: {}\r\nCache-Control: no-store\r\n", resp.body.len()));
        head.push_str(if close { "Connection: close\r\n\r\n" } else { "Connection: keep-alive\r\n\r\n" });
        self.stream.write_all(head.as_bytes())?;
        self.stream.write_all(&resp.body)?;
        self.stream.flush()
    }

    pub fn start_sse(&mut self) -> io::Result<()> {
        self.stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n: mmp/2 stream\n\n",
        )?;
        self.stream.flush()
    }

    pub fn write_sse(&mut self, frame: &str) -> io::Result<()> {
        self.stream.write_all(frame.as_bytes())?;
        self.stream.flush()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(status: u16, body: String) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: body.into_bytes(),
        }
    }

    pub fn binary(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/octet-stream".into())],
            body,
        }
    }

    pub fn with_retry_after(mut self, sec: u64) -> Self {
        self.headers.push(("Retry-After".into(), sec.to_string()));
        self
    }
}

pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Status",
    }
}
