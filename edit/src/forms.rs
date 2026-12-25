//! How a text is written in its file (257-APP-0322): the encoding and the byte order mark. The text the editor works on is
//! UTF-8 always; a file in another encoding is read into that and written back as it was, or its bytes are edited as they are.
use crate::buffer::{Buffer, Refused};
use crate::charset::{self, Charset};
use crate::document::{Changed, Document};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How the text and the bytes of its file stand for each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Form { pub charset: Charset, /** The file begins with a byte order mark, which is not in the text. */ pub mark: bool, /** The bytes of the file are what is edited, not their text. */ pub bytes: bool }

/// UTF-8 without a mark: the text goes into the file as it is.
pub const PLAIN: Form = Form { charset: Charset::Utf8, mark: false, bytes: false };

/// Of a text whose lines are long the start is enough to tell the encodings apart.
const SAMPLE: usize = 160;
/// How far the first line with other than ASCII is looked for.
const LOOKED: usize = 1 << 20;

impl Form {
    pub fn plain(self) -> bool { self.charset == Charset::Utf8 && !self.mark }
    /// Whether the file has the very bytes that are edited.
    pub fn same(self) -> bool { self.bytes || self.plain() }
    pub fn ahead(self) -> &'static [u8] { if self.mark { self.charset.mark() } else { &[] } }
    pub fn name(self) -> String { format!("{}{}", self.charset.name(), if self.mark { " with a BOM" } else { "" }) }
    /// The same for the status line.
    pub fn short(self) -> String { format!("{}{}", self.charset.name(), if self.mark { " BOM" } else { "" }) }
    /// A number for the records of what is not saved, 0 for a plain one, and what that says.
    pub fn number(self) -> u32 { charset::ALL.iter().position(|&one| one == self.charset).unwrap_or(0) as u32 | (self.mark as u32) << 8 | (self.bytes as u32) << 9 }
    pub fn of(number: u32) -> Option<Self> { Some(Self { charset: *charset::ALL.get((number & 0xFF) as usize)?, mark: number & 1 << 8 != 0, bytes: number & 1 << 9 != 0 }) }
}

/// The text of a file's bytes and how it is written there: in UTF-8 unless it is clear that they are a text in another encoding,
/// and nothing of them is lost.
pub fn understood(mut bytes: Vec<u8>) -> (Vec<u8>, Form) {
    if let Some((Charset::Utf8, skipped)) = charset::mark(&bytes).filter(|_| !crate::hex::binary(&bytes)) { bytes.drain(..skipped); return (bytes, Form { mark: true, ..PLAIN }); }
    match charset::other(&bytes) { Some((charset, mark, text)) => (text.into_bytes(), Form { charset, mark: mark > 0, bytes: false }), None => (bytes, PLAIN) }
}

/// The text of `bytes` read in `charset`, whatever it looks like, and the form it then has; none if some of them stand for nothing.
/// In UTF-8 what is wrong stays as it is.
fn read(bytes: &[u8], charset: Charset) -> Option<(Vec<u8>, Form)> {
    let mark = !charset.mark().is_empty() && bytes.starts_with(charset.mark());
    let rest = &bytes[if mark { charset.mark().len() } else { 0 }..];
    let text = if charset == Charset::Utf8 { let mut text = Vec::new(); text.try_reserve_exact(rest.len()).ok()?; text.extend_from_slice(rest); text } else { charset.whole(rest)?.into_bytes() };
    Some((text, Form { charset, mark, bytes: false }))
}

// Where the places in the `bytes` of a file are in the text they have in `form`: a place inside of a character is at its start.
fn in_text(bytes: &[u8], form: Form, places: &mut [usize]) {
    let ahead = form.ahead().len();
    if form.charset == Charset::Utf8 { for place in places { *place = place.saturating_sub(ahead); } return; }
    let (mut at, mut text, mut now) = (ahead, 0, alloc::vec![0; places.len()]);
    for (ch, len) in form.charset.letters(&bytes[ahead.min(bytes.len())..]) {
        at += len;
        text += ch.map_or(0, char::len_utf8);
        for (now, place) in now.iter_mut().zip(places.iter()) { if at <= *place { *now = text; } }
    }
    places.copy_from_slice(&now);
}

impl Document {
    // The cursor, the other end of its selection and the first byte in sight, and those of the other pane.
    fn stands(&self) -> Vec<usize> {
        let first = self.hex.map_or_else(|| self.first(), |hex| hex.top);
        [self.cursor, self.anchor.unwrap_or(self.cursor), first].into_iter().chain(self.buffer.marks.iter().copied()).collect()
    }
    // All of it in place of the text, read or written in another way; the places that `stands` gave are now those.
    pub(crate) fn turned(&mut self, form: Form, text: &[u8], places: &[usize]) -> Changed {
        let before = self.spots();
        self.buffer.turn(form, Some((0, self.buffer.len(), text)), true)?;
        self.arrived(places);
        let after = self.spots();
        self.buffer.undone_at(before, after);
        Ok(())
    }
    fn arrived(&mut self, places: &[usize]) {
        (self.cursor, self.anchor, self.goal) = (places[0], self.anchor.map(|_| places[1]), None);
        self.buffer.marks.copy_from_slice(&places[3..]);
        self.fit_views();
        match &mut self.hex { Some(hex) => hex.top = places[2], None => { self.show_from(places[2]); self.left = 0; self.settle(); } }
    }

    /// Shows the bytes of its file, or the text again. Of a file in another encoding than UTF-8 they are what is edited then.
    pub fn show_bytes(&mut self, bytes: bool) -> Changed {
        let form = self.buffer.form();
        if bytes == self.hex.is_some() { return Ok(()); }
        self.alone();
        if if bytes { form.plain() } else { !form.bytes } { self.view_bytes(bytes); return Ok(()); }
        let mut places = self.stands();
        if bytes {
            let raw = self.buffer.raw()?;
            self.buffer.in_file(&mut places);
            return self.turned(Form { bytes: true, ..form }, &raw, &places);
        }
        let raw = self.buffer.taken(0, self.buffer.len())?;
        // Changed so that they are no text in it any more, they are shown as any other bytes.
        let (text, form) = read(&raw, form.charset).unwrap_or((raw.clone(), PLAIN));
        in_text(&raw, form, &mut places);
        // Looked at and not changed: as if it had not been done.
        if self.buffer.take_back(form) { self.arrived(&places); return Ok(()); }
        self.turned(form, &text, &places)?;
        if self.hex.is_some() { self.view_bytes(false); }
        Ok(())
    }

    /// Reads the bytes of its file in another encoding; false if some of them stand for nothing in it.
    pub fn read_as(&mut self, charset: Charset) -> Result<bool, Refused> {
        let raw = self.buffer.raw()?;
        let Some((text, form)) = read(&raw, charset) else { return Ok(false) };
        self.alone();
        let mut places = self.stands();
        self.buffer.in_file(&mut places);
        in_text(&raw, form, &mut places);
        if self.buffer.form().plain() { self.view_bytes(false); }
        self.turned(form, &text, &places)?;
        Ok(true)
    }
    /// The text is to be written so from now on.
    pub fn write_as(&mut self, form: Form) -> Changed {
        self.writable()?;
        let spots = self.spots();
        self.buffer.turn(form, None, false)?;
        self.buffer.undone_at(spots.clone(), spots);
        Ok(())
    }

    /// The start of the first line with other than ASCII characters as it is in the file, or of the first one with anything.
    pub fn sample(&self) -> Vec<u8> {
        let (buffer, mut block, mut at) = (&self.buffer, [0; 4096], 0);
        let end = buffer.len().min(LOOKED);
        let far = loop {
            let got = if at < end { buffer.read(at, &mut block) } else { 0 };
            if got == 0 { break None; }
            if let Some(index) = block[..got].iter().position(|&byte| byte >= 0x80) { break Some(at + index); }
            at += got;
        };
        let line = far.map_or_else(|| (0..buffer.line_count().min(100)).find(|&line| buffer.line_end(line) > buffer.line_start(line)).unwrap_or(0), |far| buffer.line_of(far));
        let start = buffer.line_start(line).max(far.unwrap_or(0).saturating_sub(SAMPLE / 4));
        let text = buffer.bytes(start, buffer.line_end(line).min(start + SAMPLE));
        // Before the first one that is not ASCII each character of the text is one, so pairs of bytes begin where the file's do.
        if buffer.form().same() { return if start % 2 == 0 { text } else { buffer.bytes(start - 1, start - 1 + SAMPLE.min(text.len() + 1)) }; }
        let coder = buffer.form().charset.coder();
        String::from_utf8_lossy(&text).chars().filter_map(|ch| coder.bytes(ch)).flat_map(|(bytes, len)| bytes.into_iter().take(len)).collect()
    }
}

/// A line of `bytes` as `charset` has it, for the list of encodings.
pub fn preview(bytes: &[u8], charset: Charset) -> String {
    charset.decode(bytes).trim_start_matches(['\r', '\n']).chars().take(SAMPLE).map(|ch| if ch.is_control() || ch == '\u{FEFF}' { '·' } else { ch }).collect()
}

/// The first character of a text that its encoding lacks: where it is, what it is, and how many there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lacking { pub at: usize, pub ch: char, pub count: usize }

impl Buffer {
    // The characters of the text one after another, each with where it is and its length: an invalid byte is U+FFFD of length 1.
    fn characters(&self, mut visit: impl FnMut(usize, char, usize)) {
        let (mut at, mut block) = (0, [0; 4096]);
        while at < self.len() {
            let got = self.read(at, &mut block);
            if got == 0 { return; }
            // One that the block may have cut is the next one's.
            let (sure, mut i) = (if at + got < self.len() { got.saturating_sub(3).max(1) } else { got }, 0);
            while i < sure { let (ch, len) = crate::buffer::decode(&block[..got], i); visit(at + i, ch, len); i += len; }
            at += i;
        }
    }
    /// What keeps it from being saved in its encoding.
    pub fn lacking(&self) -> Option<Lacking> {
        let form = self.form();
        if form.same() || form.charset == Charset::Utf8 { return None; }
        let (coder, mut first) = (form.charset.coder(), None::<Lacking>);
        self.characters(|at, ch, len| if ch == '\u{FFFD}' && len == 1 || coder.bytes(ch).is_none() { first.get_or_insert(Lacking { at, ch, count: 0 }).count += 1; });
        first
    }
    /// The bytes its file has once it is saved.
    pub fn raw(&self) -> Result<Vec<u8>, Refused> {
        let form = self.form();
        if form.same() { return self.taken(0, self.len()); }
        if self.lacking().is_some() { return Err(Refused::Lacking); }
        let mut len = [self.len()];
        self.in_file(&mut len);
        let mut raw = Vec::new();
        raw.try_reserve_exact(len[0]).map_err(|_| Refused::NoMemory)?;
        self.encoded(&mut |part| { raw.extend_from_slice(part); Ok(()) }, &mut |_| true).map_err(|_| Refused::Lacking)?;
        Ok(raw)
    }
    /// Where places in the text are in the bytes of its file.
    pub fn in_file(&self, places: &mut [usize]) {
        let form = self.form();
        if form.same() { return; }
        let mut now = alloc::vec![form.ahead().len(); places.len()];
        if form.charset == Charset::Utf8 { for (now, place) in now.iter_mut().zip(places.iter()) { *now += place; } }
        else {
            let coder = form.charset.coder();
            self.characters(|at, ch, _| { let len = coder.bytes(ch).map_or(1, |(_, len)| len); for (now, place) in now.iter_mut().zip(places.iter()) { if at < *place { *now += len; } } });
        }
        places.copy_from_slice(&now);
    }
    /// Gives the bytes of its file to `put` a part at a time, the mark first; `told` hears how far in the text that is and says
    /// whether to go on.
    pub(crate) fn encoded(&self, put: &mut dyn FnMut(&[u8]) -> Result<(), String>, told: &mut dyn FnMut(usize) -> bool) -> Result<(), String> {
        const PART: usize = 256 << 10;
        let (form, mut part) = (self.form(), Vec::new());
        part.try_reserve_exact(PART + 4).map_err(|_| String::from(Refused::NoMemory.text()))?;
        part.extend_from_slice(form.ahead());
        let (coder, mut failed) = (form.charset.coder(), None);
        self.characters(|at, ch, len| {
            if failed.is_some() { return; }
            match coder.bytes(ch).filter(|_| len > 1 || ch != '\u{FFFD}') { Some((bytes, len)) => part.extend_from_slice(&bytes[..len]), None if form.charset == Charset::Utf8 => part.extend(self.byte(at)), None => failed = Some(String::from(Refused::Lacking.text())) }
            if part.len() < PART { return; }
            failed = if told(at) { put(&part).err() } else { Some(String::from("stopped")) };
            part.clear();
        });
        match failed { Some(why) => Err(why), None if part.is_empty() => Ok(()), None => put(&part) }
    }
}
