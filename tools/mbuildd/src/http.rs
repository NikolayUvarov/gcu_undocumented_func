//! HTTP/1.1 connection framing for `tools/mbuildd` (`650-DEV-0014`): strict bounded headers and `Content-Length` bodies.

use crate::protocol::MAX_BODY_BYTES;
use std::io::{self, Read, Write};

pub const HEAD_MAX: usize = 16 * 1024;
pub const HEADERS_MAX: usize = 64;
pub const TARGET_MAX: usize = 1024;

#[derive(Clone, Debug)]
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
}

pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    pub fn json(status: u16, json_text: String) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: json_text.into_bytes(),
        }
    }

    pub fn text(status: u16, msg: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: format!("{msg}\n").into_bytes(),
        }
    }
}

pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        206 => "Partial Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Error",
    }
}

#[derive(Debug)]
pub enum ReadError {
    Closed,
    Bad(u16, String),
    Io(io::Error),
}

impl From<io::Error> for ReadError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub struct Conn<S: Read + Write> {
    pub stream: S,
    buf: Vec<u8>,
}

impl<S: Read + Write> Conn<S> {
    pub fn new(stream: S) -> Self {
        Self { stream, buf: Vec::new() }
    }

    fn fill(&mut self) -> Result<usize, ReadError> {
        let mut chunk = [0u8; 8192];
        let n = self.stream.read(&mut chunk)?;
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(n)
    }

    pub fn read_request(&mut self) -> Result<Request, ReadError> {
        let end = loop {
            if let Some(i) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            if self.buf.len() > HEAD_MAX {
                return Err(ReadError::Bad(431, "request header exceeds 16 KiB".into()));
            }
            if self.fill()? == 0 {
                return Err(if self.buf.is_empty() {
                    ReadError::Closed
                } else {
                    ReadError::Bad(400, "connection closed mid-header".into())
                });
            }
        };
        if end > HEAD_MAX {
            return Err(ReadError::Bad(431, "request header exceeds 16 KiB".into()));
        }
        let head = std::str::from_utf8(&self.buf[..end])
            .map_err(|_| ReadError::Bad(400, "request header is not UTF-8".into()))?
            .to_string();
        self.buf.drain(..end + 4);

        let mut lines = head.split("\r\n");
        let line = lines.next().unwrap_or("");
        let mut parts = line.split(' ');
        let (Some(method), Some(target), Some(version), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(ReadError::Bad(400, "malformed HTTP request line".into()));
        };
        let close_by_ver = match version {
            "HTTP/1.1" => false,
            "HTTP/1.0" => true,
            _ => return Err(ReadError::Bad(505, "HTTP/1.1 or HTTP/1.0 required".into())),
        };
        if !matches!(method, "GET" | "HEAD" | "POST") {
            return Err(ReadError::Bad(405, "GET, HEAD or POST only".into()));
        }
        if !target.starts_with('/') || target.len() > TARGET_MAX || target.bytes().any(|b| !(0x21..=0x7e).contains(&b)) {
            return Err(ReadError::Bad(400, "invalid request target".into()));
        }

        let mut headers = Vec::new();
        for l in lines {
            if l.starts_with(' ') || l.starts_with('\t') {
                return Err(ReadError::Bad(400, "folded headers are not supported".into()));
            }
            let (k, v) = l.split_once(':').ok_or_else(|| ReadError::Bad(400, "header missing ':'".into()))?;
            if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)) {
                return Err(ReadError::Bad(400, "invalid header name".into()));
            }
            headers.push((k.to_string(), v.trim().to_string()));
            if headers.len() > HEADERS_MAX {
                return Err(ReadError::Bad(431, "over 64 request headers".into()));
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
            return Err(ReadError::Bad(501, "Transfer-Encoding is not supported; use Content-Length".into()));
        }
        let lengths = find("content-length");
        let length = match lengths.as_slice() {
            [] if method == "POST" => return Err(ReadError::Bad(411, "POST requires Content-Length".into())),
            [] => 0,
            [one] if !one.is_empty() && one.len() <= 10 && one.bytes().all(|b| b.is_ascii_digit()) => {
                one.parse::<usize>().map_err(|_| ReadError::Bad(400, "invalid Content-Length".into()))?
            }
            _ => return Err(ReadError::Bad(400, "single decimal Content-Length required".into())),
        };
        if method != "POST" && length != 0 {
            return Err(ReadError::Bad(400, "GET and HEAD must not carry a request body".into()));
        }
        if length > MAX_BODY_BYTES {
            return Err(ReadError::Bad(
                413,
                format!("request body ({length} bytes) exceeds {MAX_BODY_BYTES} bytes (1 MiB patch limit, MC-11.5)"),
            ));
        }

        let close = close_by_ver || find("connection").iter().any(|v| v.eq_ignore_ascii_case("close"));
        while self.buf.len() < length {
            if self.fill()? == 0 {
                return Err(ReadError::Bad(400, "connection closed mid-body".into()));
            }
        }
        let body: Vec<u8> = self.buf.drain(..length).collect();
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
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
        let conn = if close { "close" } else { "keep-alive" };
        let head = format!(
            "HTTP/1.1 {} {}\r\nDate: {}\r\nServer: mbuildd\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: {}\r\n\r\n",
            resp.status,
            reason(resp.status),
            httpd::date::http(SystemTime::now()),
            resp.content_type,
            resp.body.len(),
            conn,
        );
        self.stream.write_all(head.as_bytes())?;
        self.stream.write_all(&resp.body)?;
        self.stream.flush()
    }
}

use std::time::SystemTime;
