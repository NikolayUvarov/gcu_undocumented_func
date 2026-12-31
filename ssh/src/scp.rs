//! The old SCP protocol's far side (265-NET-0115), as OpenSSH's `scp -O` asks for it by a command: `scp -t PATH` takes
//! files, `scp -f PATH` gives one. Over the SFTP subsystem's files and paths, so within the same root and rights. Files
//! alone: `-r` is refused with a message. Times and modes are read past, as SFTP's are. The client is not trusted: its
//! lines are bounded, a file's name is one name, and its bytes are counted against the length it gave.
use crate::server::{normal, Files, FAILURE, NO_SUCH_FILE, PERMISSION_DENIED};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The longest line taken: a file's mode, length and name.
const LINE_MAX: usize = 1024 + 32;

/// What the server does after the client's bytes.
pub enum Next {
    /// More of the client's bytes are awaited.
    Wait,
    /// The file's bytes are due: `Copy::read` until it gives none.
    Body,
    /// The copy's end, with its exit status.
    Done(u32),
}

#[derive(PartialEq)]
enum At {
    /// Taking: a line from the client. Giving: its word to start.
    Line,
    /// Taking: a file's bytes.
    Body,
    /// Taking: the client's word that it sent them all.
    Sent,
    /// Giving: its word on the file's line, then on the file.
    Header,
    Given,
}

struct Open { handle: u32, name: String, at: u64, size: u64, error: Option<u32> }

pub struct Copy { takes: bool, path: String, directory: bool, failed: bool, at: At, line: Vec<u8>, file: Option<Open> }

fn why(code: u32) -> &'static str {
    match code { NO_SUCH_FILE => "no such file", PERMISSION_DENIED => "permission denied", _ => "failure" }
}

// A path as the client's user wrote it for a shell: its quotes and backslashes taken off, nothing expanded.
fn unquoted(text: &str) -> String {
    let (mut out, mut quote, mut chars) = (String::new(), None, text.chars());
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None | Some('"'), '\\') => out.extend(chars.next()),
            _ => out.push(c),
        }
    }
    out
}

/// The copy `command` asks for; None: it is not the old protocol's. An error is for the client to print.
pub fn asked(command: &str) -> Option<Result<Copy, &'static str>> {
    let mut rest = command.trim().strip_prefix("scp ")?.trim_start();
    let (mut takes, mut directory, mut recursive) = (None, false, false);
    while let Some(options) = rest.strip_prefix('-') {
        let (word, after) = options.split_once(' ').unwrap_or((options, ""));
        rest = after.trim_start();
        if word == "-" { break; }
        for c in word.chars() {
            match c { 't' => takes = Some(true), 'f' => takes = Some(false), 'd' => directory = true, 'r' => recursive = true, 'p' | 'q' | 'v' => {}, _ => return None }
        }
    }
    let takes = takes?;
    if recursive { return Some(Err("directories are copied over SFTP alone: scp -s -r")); }
    let Some(path) = normal(&unquoted(rest)) else { return Some(Err("a path outside the files, or with a control character")) };
    Some(Ok(Copy { takes, path, directory, failed: false, at: At::Line, line: Vec::new(), file: None }))
}

/// An error as the client prints it.
pub fn error(text: &str) -> Vec<u8> { format!("\u{1}scp: {text}\n").into_bytes() }

impl Copy {
    /// The first word: the side that takes files says it is ready.
    pub fn start(&mut self, files: &mut dyn Files, out: &mut Vec<u8>) -> Next {
        if !self.takes { return Next::Wait; }
        if self.directory && !files.stat(&self.path).is_ok_and(|a| a.directory) {
            out.extend_from_slice(&error(&format!("{}: not a directory", self.path)));
            return Next::Done(1);
        }
        out.push(0);
        Next::Wait
    }

    /// The client's bytes. `wrote` is told of each file opened to be written.
    pub fn take(&mut self, mut data: &[u8], files: &mut dyn Files, wrote: &mut dyn FnMut(&str), out: &mut Vec<u8>) -> Next {
        while let Some(&first) = data.first() {
            if self.at == At::Body {
                let Some(file) = &mut self.file else { return self.end(files) };
                let n = (data.len() as u64).min(file.size - file.at) as usize;
                if file.error.is_none() { file.error = files.write(file.handle, file.at, &data[..n]).err(); }
                file.at += n as u64;
                data = &data[n..];
                if file.at == file.size { self.at = At::Sent; }
                continue;
            }
            // An answer is one byte, or 1 or 2 with a line that says why; a line of the taking side ends with LF.
            data = &data[1..];
            if self.line.is_empty() && first == 0 { if let Some(next) = self.word(true, files, out) { return next; } continue; }
            if first != b'\n' {
                if self.line.len() >= LINE_MAX { out.extend_from_slice(&error("a line too long")); self.failed = true; return self.end(files); }
                self.line.push(first);
                continue;
            }
            let line = core::mem::take(&mut self.line);
            if !self.takes || self.at != At::Line || matches!(line.first(), Some(1 | 2)) {
                self.failed = true;
                if line.first() == Some(&2) { return self.end(files); }
                if let Some(next) = self.word(false, files, out) { return next; }
                continue;
            }
            match self.header(&line, files, wrote) {
                Ok(()) => out.push(0),
                Err(text) => { self.failed = true; out.extend_from_slice(&error(&text)); }
            }
        }
        Next::Wait
    }

    // The client's answer, `yes` or not, to what was sent last.
    fn word(&mut self, yes: bool, files: &mut dyn Files, out: &mut Vec<u8>) -> Option<Next> {
        match self.at {
            At::Line if self.takes => None,
            At::Line if !yes => Some(self.end(files)),
            // Giving: the client is ready for the file's line.
            At::Line => {
                let name = self.path.rsplit('/').next().unwrap_or("");
                let size = match files.stat(&self.path) {
                    Ok(a) if a.directory => Err("not a regular file"),
                    Ok(a) => files.open(&self.path, false, false, false).map(|handle| (handle, a.size)).map_err(why),
                    Err(code) => Err(why(code)),
                };
                match size {
                    Ok((handle, size)) => {
                        out.extend_from_slice(format!("C0644 {size} {name}\n").as_bytes());
                        self.file = Some(Open { handle, name: self.path.clone(), at: 0, size, error: None });
                        self.at = At::Header;
                        None
                    }
                    Err(text) => { out.extend_from_slice(&error(&format!("{}: {text}", self.path))); self.failed = true; Some(self.end(files)) }
                }
            }
            At::Header if yes => { self.at = At::Given; Some(Next::Body) }
            At::Header | At::Given => Some(self.end(files)),
            At::Body => None,
            At::Sent => {
                self.at = At::Line;
                let file = self.file.take()?;
                let closed = files.close(file.handle);
                match file.error.or(closed.err()) {
                    None => out.push(0),
                    Some(code) => { self.failed = true; out.extend_from_slice(&error(&format!("{}: {}", file.name, why(code)))); }
                }
                None
            }
        }
    }

    // `C<mode> <length> <name>`: the file opened to be written. `T…`, the times, is read past.
    fn header(&mut self, line: &[u8], files: &mut dyn Files, wrote: &mut dyn FnMut(&str)) -> Result<(), String> {
        let text = core::str::from_utf8(line).map_err(|_| String::from("a name not in UTF-8"))?;
        if text.starts_with('T') { return Ok(()); }
        if text.starts_with('D') || text == "E" { return Err("directories are copied over SFTP alone: scp -s -r".into()); }
        let mut words = text.strip_prefix('C').ok_or("not a file's line")?.splitn(3, ' ');
        let (mode, size, name) = (words.next().unwrap_or(""), words.next().unwrap_or(""), words.next().unwrap_or(""));
        let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
        let size = Some(size).filter(|s| digits(mode) && digits(s)).and_then(|s| s.parse().ok()).ok_or("not a file's line")?;
        // One name: neither a way elsewhere nor the directory itself.
        if name.is_empty() || name == "." || name == ".." || name.contains('/') { return Err(format!("{name:?}: not a file's name")); }
        let path = match files.stat(&self.path) { Ok(a) if a.directory => normal(&format!("{}/{name}", self.path)).ok_or("a name with a control character")?, _ => self.path.clone() };
        let handle = files.open(&path, true, true, true).map_err(|code| format!("{path}: {}", why(code)))?;
        wrote(&path);
        self.file = Some(Open { handle, name: path, at: 0, size, error: None });
        self.at = if size == 0 { At::Sent } else { At::Body };
        Ok(())
    }

    /// Giving: the file's next bytes, at most `most`; after them its end, and then None. A file that has become shorter
    /// than its line said is filled up with zeros and named as failed.
    pub fn read(&mut self, most: usize, files: &mut dyn Files) -> Option<Vec<u8>> {
        let file = self.file.as_mut()?;
        if file.at == file.size {
            let (error_code, name) = (file.error, file.name.clone());
            let _ = files.close(file.handle);
            self.file = None;
            self.failed |= error_code.is_some();
            return Some(match error_code { None => alloc::vec![0], Some(code) => error(&format!("{name}: {}", why(code))) });
        }
        let mut bytes = alloc::vec![0; (file.size - file.at).min(most as u64) as usize];
        if file.error.is_none() {
            match files.read(file.handle, file.at, &mut bytes) { Ok(0) => file.error = Some(FAILURE), Ok(n) => bytes.truncate(n), Err(code) => file.error = Some(code) }
        }
        file.at += bytes.len() as u64;
        Some(bytes)
    }

    /// The copy's end: also when the client goes in the middle of a file.
    pub fn end(&mut self, files: &mut dyn Files) -> Next {
        if let Some(file) = self.file.take() { let _ = files.close(file.handle); self.failed = true; }
        Next::Done(self.failed as u32)
    }
}
