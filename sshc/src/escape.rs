//! The escapes `sshc` takes at the start of a line, as OpenSSH's client does (265-APP-0169): `~.` closes the session,
//! `~?` lists the escapes, `~~` sends one `~`. A `~` before anything else is sent with it. A line starts after Enter
//! (CR or LF) and at the session's start.

use alloc::vec::Vec;

/// What a key does.
#[derive(Debug, PartialEq, Eq)]
pub enum Act { Send(Vec<u8>), Close, Help }

/// Where the typing is: at a line's start, and whether a `~` waits for the key after it.
pub struct Escape { start: bool, tilde: bool }

impl Default for Escape { fn default() -> Self { Self::new() } }

impl Escape {
    pub const fn new() -> Self { Self { start: true, tilde: false } }

    /// True while a `~` typed at a line's start waits for the next key.
    pub fn waiting(&self) -> bool { self.tilde }

    /// One key, as the bytes the terminal sends for it.
    pub fn key(&mut self, bytes: &[u8]) -> Act {
        if bytes.is_empty() { return Act::Send(Vec::new()); }
        if core::mem::take(&mut self.tilde) {
            match bytes {
                b"." => return Act::Close,
                b"?" => return Act::Help, // still at the line's start: another escape may follow
                b"~" => { self.start = false; return Act::Send(b"~".to_vec()); }
                _ => { let mut sent = b"~".to_vec(); sent.extend_from_slice(bytes); self.after(bytes); return Act::Send(sent); }
            }
        }
        if self.start && bytes == b"~" { self.tilde = true; return Act::Send(Vec::new()); }
        self.after(bytes);
        Act::Send(bytes.to_vec())
    }

    fn after(&mut self, bytes: &[u8]) { self.start = matches!(bytes.last(), Some(b'\r' | b'\n')); }
}

/// What `~?` shows.
pub const HELP: [&str; 4] = [
    " Escapes, typed at the start of a line:",
    "  ~.  close the session      ~?  these lines      ~~  send one ~",
    " Shift+PgUp, Shift+PgDn: the scrollback",
    " Any other key goes on to the server.",
];
