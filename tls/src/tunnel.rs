//! A client's way to its server through its grant's proxy, in the proxy-only mode (104000-NET-0123): the `CONNECT` request
//! (RFC 9110, section 9.3.6) and the head of the answer, taken as its bytes arrive. No input or output of its own:
//! `tests/tls_tunnel_host.rs` runs it on the host.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The longest head a proxy may answer with; a longer one is no answer.
pub const HEAD_MAX: usize = 4096;
/// What the log shows of a refusal's status line, at most.
const LINE_MAX: usize = 80;

#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// The head goes on.
    More,
    /// The tunnel is open; what came after the head is the server's.
    Open(Vec<u8>),
    /// The proxy will not connect: its status line, what is printable of it.
    Refused(String),
    /// Not an answer of an HTTP proxy, or a head too long.
    Bad(&'static str),
}

/// The request for a tunnel to `name`:`port`. `name` is one TLS takes as a server name, so it holds no space or control.
pub fn request(name: &str, port: u16) -> String { format!("CONNECT {name}:{port} HTTP/1.1\r\nHost: {name}:{port}\r\nUser-Agent: MIND-Core\r\n\r\n") }

/// The answer so far.
#[derive(Default)]
pub struct Tunnel { head: Vec<u8> }

impl Tunnel {
    /// Takes what has arrived. Fields are not read: a tunnel's answer has no body whatever they say (RFC 9110, 9.3.6), and
    /// a refusal ends the connection. An interim answer (1xx) is passed over.
    pub fn take(&mut self, arrived: &[u8]) -> Answer {
        self.head.extend_from_slice(arrived);
        loop {
            let start = b"HTTP/1.";
            if !self.head.starts_with(&start[..self.head.len().min(start.len())]) { return Answer::Bad("NOT HTTP/1"); }
            let Some(end) = self.head.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4) else {
                return if self.head.len() > HEAD_MAX { Answer::Bad("A HEAD TOO LONG") } else { Answer::More };
            };
            if end > HEAD_MAX { return Answer::Bad("A HEAD TOO LONG"); }
            let line = self.head.split(|&b| b == b'\r').next().unwrap_or(&[]);
            // `HTTP/1.x NNN`, then a space or the line's end.
            let status = match line { [_, _, _, _, _, _, _, b'0'..=b'9', b' ', a @ b'1'..=b'5', b @ b'0'..=b'9', c @ b'0'..=b'9', rest @ ..] if rest.first().is_none_or(|&b| b == b' ') => [*a, *b, *c], _ => return Answer::Bad("NO STATUS") };
            match status[0] {
                b'1' => { self.head.drain(..end); }
                b'2' => return Answer::Open(self.head.split_off(end)),
                _ => return Answer::Refused(line.iter().take(LINE_MAX).map(|&b| if (0x20..0x7F).contains(&b) { b as char } else { '?' }).collect()),
            }
        }
    }
}
