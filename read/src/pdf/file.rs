//! A PDF file as numbered objects (ISO 32000-1, 7.5): where each lies by the file's own tables, old and new, and by a
//! search through the whole file where these are wrong. A file is what strangers wrote: whatever it says is bounded.
use super::crypt::Crypt;
use mind::charset::Charset;
use super::filter;
use super::value::{blank, Dict, Reader, Stream, Token, Value};
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, OnceCell, RefCell};

/// What a file may have: objects, tables one after another, bytes unpacked of one stream that holds objects.
const OBJECTS: usize = 1 << 20;
const TABLES: usize = 1024;
const HELD: usize = 32 << 20;
/// Streams of objects kept unpacked at once, in bytes.
const KEPT: usize = 4 << 20;
/// One object leads to another at most this many times.
const LINKS: usize = 32;
/// Objects read to read another: a stream's length, a stream of objects.
const NESTED: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lies { /** At a byte of the file. */ At(u32), /** In a stream of objects, the so-manieth there. */ In(u32, u32), Nowhere }

pub struct File {
    pub data: Cow<'static, [u8]>,
    /// How far the offsets are from the file's first byte: some files have other bytes before the mark.
    base: usize,
    table: BTreeMap<u32, Lies>,
    pub trailer: Dict,
    crypt: Option<Crypt>,
    /// The objects found by going through the file, if one was not where it should be.
    found: OnceCell<BTreeMap<u32, Lies>>,
    held: RefCell<Vec<(u32, Rc<Held>)>>,
    /// The streams of objects being read: one that is in itself is in none.
    reading: RefCell<BTreeSet<u32>>,
    nested: Cell<u32>,
    /// The file is being gone through: what is not where its table says is not looked for.
    searching: Cell<bool>,
}

// A stream of objects unpacked, and where each begins, with its number.
struct Held { data: Vec<u8>, objects: Vec<(u32, usize)> }

/// Why a file is not opened.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused { /** No page can be found. */ Damaged, /** It wants a password. */ Locked, /** It is protected in a way that is not known here. */ Unknown(String) }

// A text in Latin-1 and in Windows-1251, where they have its letters.
fn old(text: &str) -> [Option<Vec<u8>>; 2] {
    let coder = Charset::Windows1251.coder();
    [text.chars().map(|ch| u8::try_from(ch as u32).ok()).collect(), text.chars().map(|ch| coder.bytes(ch).map(|(bytes, _)| bytes[0])).collect()]
}

impl File {
    /// Whether the bytes are a PDF file's: its mark is among the first 1024.
    pub fn is(data: &[u8]) -> bool { mark(data).is_some() }

    pub fn open(data: impl Into<Cow<'static, [u8]>>, password: &[u8]) -> Result<Self, Refused> {
        let data = data.into();
        let base = mark(&data).ok_or(Refused::Damaged)?;
        let mut file = Self { data, base, table: BTreeMap::new(), trailer: Dict::default(), crypt: None, found: OnceCell::new(), held: RefCell::default(), reading: RefCell::default(), nested: Cell::new(0), searching: Cell::new(false) };
        let told = file.told() && file.lock(password).map_or_else(|why| if why == Refused::Damaged { Ok(false) } else { Err(why) }, |_| Ok(true))?;
        if !told || !file.rooted() {
            // The tables lead nowhere: the file is gone through, once more when it can be deciphered.
            file.forget();
            if !told || file.trailer.get("Root").is_null() { file.trailer = file.any_trailer(); }
            file.lock(password)?;
            file.forget();
        }
        Ok(file)
    }

    fn forget(&mut self) { self.table.clear(); self.held.borrow_mut().clear(); self.found.take(); }

    fn lock(&mut self, password: &[u8]) -> Result<(), Refused> {
        self.crypt = None;
        let lock = self.value(self.trailer.get("Encrypt"));
        let Some(dict) = lock.dict() else { return Ok(()) };
        let name = self.value(self.trailer.get("ID")).list().and_then(|list| list.first()).and_then(|first| self.value(first).text().map(Vec::from)).unwrap_or_default();
        // What the lock's own texts say is never deciphered.
        let dict = self.whole(dict);
        let mut crypt = Crypt::new(&dict, &name, password);
        // Old locks take bytes and do not say of what letters: such a password is tried as code pages have it too.
        for old in core::str::from_utf8(password).ok().filter(|text| !text.is_ascii()).map(old).into_iter().flatten().flatten() { if matches!(crypt, Err(Refused::Locked)) { crypt = Crypt::new(&dict, &name, &old); } }
        self.crypt = Some(crypt?);
        self.held.borrow_mut().clear();
        self.found.take();
        Ok(())
    }

    pub fn is_protected(&self) -> bool { self.crypt.is_some() }

    // A dictionary with what its entries lead to in their place, one level down.
    fn whole(&self, dict: &Dict) -> Dict { Dict(dict.0.iter().map(|(name, value)| (name.clone(), self.value(value))).collect()) }

    fn rooted(&self) -> bool { self.value(self.trailer.get("Root")).dict().is_some_and(|root| self.value(root.get("Pages")).dict().is_some()) }

    /// What a value is: that of the object it leads to, if it leads to one.
    pub fn value(&self, value: &Value) -> Value {
        let mut value = value.clone();
        for _ in 0..LINKS { match value { Value::Object(number) => value = self.object(number), value => return value } }
        Value::Null
    }
    pub fn get(&self, dict: &Dict, name: &str) -> Value { self.value(dict.get(name)) }

    pub fn object(&self, number: u32) -> Value {
        if self.nested.get() >= NESTED { return Value::Null; }
        self.nested.set(self.nested.get() + 1);
        let value = self.looked(number);
        self.nested.set(self.nested.get() - 1);
        value
    }

    fn looked(&self, number: u32) -> Value {
        let told = self.table.get(&number).copied();
        if told == Some(Lies::Nowhere) { return Value::Null; }
        if let Some(value) = told.and_then(|lies| self.at(number, lies)) { return value; }
        if self.searching.get() { return Value::Null; }
        let found = self.found.get_or_init(|| self.search());
        found.get(&number).copied().filter(|&lies| Some(lies) != told).and_then(|lies| self.at(number, lies)).unwrap_or_default()
    }

    fn at(&self, number: u32, lies: Lies) -> Option<Value> {
        match lies {
            Lies::Nowhere => None,
            Lies::At(at) => {
                let mut reader = Reader::new(&self.data, at as usize);
                let (own, age) = heading(&mut reader)?;
                if own != number { return None; }
                self.read(&mut reader, (own, age), true)
            }
            Lies::In(stream, nth) => {
                let held = self.held(stream)?;
                // The table's word for its place, or else its number.
                let at = held.objects.get(nth as usize).filter(|one| one.0 == number).or_else(|| held.objects.iter().find(|one| one.0 == number))?.1;
                Reader::new(&held.data, at).value()?.ok()
            }
        }
    }

    // The value of an object after its heading, with its stream if it has one.
    fn read(&self, reader: &mut Reader, object: (u32, u16), open: bool) -> Option<Value> {
        let value = match reader.value() { Some(Ok(value)) => value, Some(Err(_)) => return Some(Value::Null), None => return None };
        let value = match &self.crypt { Some(crypt) if open => crypt.texts(value, object), _ => value };
        let Value::Dict(dict) = &value else { return Some(value) };
        let mut ahead = reader.clone();
        if !matches!(ahead.token(), Some(Token::Word(b"stream"))) { return Some(value); }
        let mut at = ahead.at;
        // The word ends with a line's end; some writers leave a blank before it, or its first half alone.
        while matches!(self.data.get(at), Some(b' ' | b'\t')) { at += 1; }
        if self.data.get(at) == Some(&b'\r') { at += 1; }
        if self.data.get(at) == Some(&b'\n') { at += 1; }
        let at = at.min(self.data.len());
        let len = match dict.get("Length") { Value::Object(number) if *number == object.0 => None, length => self.value(length).count() };
        let right = |len: usize| at.checked_add(len).filter(|&end| end <= self.data.len()).is_some_and(|end| {
            let after = self.data[end..].iter().take(4).take_while(|&&b| blank(b)).count();
            self.data[end + after..].starts_with(b"endstream") || self.data[end + after..].starts_with(b"endobj")
        });
        let len = len.filter(|&len| right(len)).unwrap_or_else(|| {
            let end = at + find(&self.data[at..], b"endstream").or_else(|| find(&self.data[at..], b"endobj")).unwrap_or(self.data.len() - at);
            // The line's end before the word is none of the data.
            let end = if self.data[at..end].ends_with(b"\r\n") { end - 2 } else if self.data[at..end].ends_with(b"\n") || self.data[at..end].ends_with(b"\r") { end - 1 } else { end };
            end - at
        });
        reader.at = at + len;
        Some(Value::Stream(Rc::new(Stream { dict: (**dict).clone(), at, len, object })))
    }

    /// The bytes of a stream as they are in the file, but deciphered.
    pub fn raw(&self, stream: &Stream) -> Vec<u8> {
        let data = &self.data[stream.at..stream.at + stream.len];
        // The tables of the new kind are never enciphered.
        match &self.crypt { Some(crypt) if !stream.dict.get("Type").is("XRef") => crypt.stream(data, stream.object, &stream.dict), _ => data.into() }
    }

    /// The bytes of a stream unpacked, at most so many, and the way they are still packed if it is one of a picture.
    pub fn unpacked(&self, stream: &Stream, most: usize) -> filter::Unpacked { filter::unpacked(self, stream, most) }

    fn held(&self, number: u32) -> Option<Rc<Held>> {
        if let Some((_, held)) = self.held.borrow().iter().find(|one| one.0 == number) { return Some(held.clone()); }
        if !self.reading.borrow_mut().insert(number) { return None; }
        let held = self.unheld(number);
        self.reading.borrow_mut().remove(&number);
        let held = Rc::new(held?);
        let mut kept = self.held.borrow_mut();
        kept.push((number, held.clone()));
        while kept.len() > 1 && kept.iter().map(|one| one.1.data.len()).sum::<usize>() > KEPT { kept.remove(0); }
        Some(held)
    }

    fn unheld(&self, number: u32) -> Option<Held> {
        let value = match self.table.get(&number).or_else(|| self.found.get()?.get(&number)) { Some(&lies @ Lies::At(_)) => self.at(number, lies)?, _ => return None };
        let stream = value.stream()?;
        let first = self.get(&stream.dict, "First").count()?;
        let count = self.get(&stream.dict, "N").count()?.min(OBJECTS);
        let data = self.unpacked(stream, HELD).data;
        let mut reader = Reader::new(&data, 0);
        let mut objects = Vec::new();
        for _ in 0..count {
            let (Some(Token::Number(number)), Some(Token::Number(at))) = (reader.token(), reader.token()) else { break };
            objects.push((number as u32, first.saturating_add(at as usize).min(data.len())));
        }
        Some(Held { data, objects })
    }

    // ---- The tables ----

    // Reads the tables from the last one on; whether they said anything.
    fn told(&mut self) -> bool {
        let tail = self.data.len().saturating_sub(2048);
        let Some(at) = rfind(&self.data[tail..], b"startxref") else { return false };
        let Some(Token::Number(first)) = Reader::new(&self.data, tail + at + 9).token() else { return false };
        let (mut next, mut seen) = (alloc::vec![first as usize], BTreeSet::new());
        let mut whole = false;
        while let Some(at) = next.pop() {
            if seen.len() >= TABLES || !seen.insert(at) { continue; }
            let Some((trailer, hidden)) = self.section(at.saturating_add(self.base)).or_else(|| if self.base > 0 { self.section(at) } else { None }) else { return false };
            // A file of both kinds: its table of the new kind says more than the older ones.
            if let Some(at) = trailer.get("Prev").count() { next.push(at); }
            if let Some(at) = hidden { next.push(at); }
            // The last trailer is the file's own.
            if !whole { self.trailer = trailer; whole = true; } else if self.trailer.get("Root").is_null() { self.trailer.0.extend(trailer.0); }
        }
        whole
    }

    // One table and its trailer, and where the table of the new kind beside it is.
    fn section(&mut self, at: usize) -> Option<(Dict, Option<usize>)> {
        if at >= self.data.len() { return None; }
        let data = core::mem::take(&mut self.data);
        let mut reader = Reader::new(&data, at);
        let found = match reader.token() {
            Some(Token::Word(b"xref")) => self.old_table(&mut reader).map(|trailer| { let hidden = trailer.get("XRefStm").count(); (trailer, hidden) }),
            _ => None,
        };
        self.data = data;
        if found.is_some() { return found; }
        // A stream: its first bytes are an object's heading.
        let mut reader = Reader::new(&self.data, at);
        let object = heading(&mut reader)?;
        let value = self.read(&mut reader, object, false)?;
        let stream = value.stream()?;
        if !stream.dict.get("Type").is("XRef") { return None; }
        let data = self.unpacked(stream, HELD).data;
        let wide: Vec<usize> = stream.dict.get("W").list()?.iter().map(|n| n.count().unwrap_or(0)).collect();
        let [kinds, seconds, thirds] = *wide.first_chunk::<3>()?;
        let row = kinds.checked_add(seconds)?.checked_add(thirds)?;
        if row == 0 || row > 32 { return None; }
        let size = stream.dict.get("Size").count()?;
        let index: Vec<usize> = stream.dict.get("Index").list().map_or(alloc::vec![0, size], |list| list.iter().map(|n| n.count().unwrap_or(0)).collect());
        let mut rows = data.chunks_exact(row);
        for part in index.chunks_exact(2) {
            for number in part[0]..part[0].saturating_add(part[1]) {
                let Some(row) = rows.next() else { break };
                let field = |from: usize, wide: usize| row[from..from + wide].iter().fold(0u64, |n, &b| n << 8 | b as u64);
                let (second, third) = (field(kinds, seconds), field(kinds + seconds, thirds));
                self.lies(number, match if kinds == 0 { 1 } else { field(0, kinds) } {
                    0 => Lies::Nowhere,
                    1 => Lies::At((second as usize).saturating_add(self.base).min(u32::MAX as usize) as u32),
                    2 => Lies::In(second as u32, third as u32),
                    _ => continue,
                });
            }
        }
        Some((stream.dict.clone(), None))
    }

    // What a table says of an object counts if no later one spoke of it.
    fn lies(&mut self, number: usize, lies: Lies) { if number <= u32::MAX as usize && self.table.len() < OBJECTS { self.table.entry(number as u32).or_insert(lies); } }

    fn old_table(&mut self, reader: &mut Reader) -> Option<Dict> {
        loop {
            let first = match reader.token()? { Token::Number(n) => n, Token::Word(b"trailer") => break, _ => return None };
            let Token::Number(count) = reader.token()? else { return None };
            let mut first = first as usize;
            for i in 0..count as usize {
                let from = reader.at;
                let (Token::Number(at), Token::Number(age), Token::Word(kind)) = (reader.token()?, reader.token()?, reader.token()?) else {
                    // Fewer rows than were said.
                    reader.at = from;
                    break;
                };
                // Tables that begin with object 1 and have the row of object 0 are written by some programs.
                if i == 0 && first == 1 && kind == b"f" && age == 65535.0 && at == 0.0 { first = 0; }
                match kind {
                    b"n" if at > 0.0 => self.lies(first + i, Lies::At((at as usize).saturating_add(self.base).min(u32::MAX as usize) as u32)),
                    b"f" => self.lies(first + i, Lies::Nowhere),
                    _ => {}
                }
            }
        }
        match reader.value()? { Ok(Value::Dict(dict)) => Some((*dict).clone()), _ => None }
    }

    // Goes through the file for the headings of objects: `5 0 obj`; the last of a number counts. Then for what the streams of
    // objects hold.
    fn search(&self) -> BTreeMap<u32, Lies> {
        self.searching.set(true);
        let found = self.gone_through();
        self.searching.set(false);
        found
    }

    fn gone_through(&self) -> BTreeMap<u32, Lies> {
        let (mut found, mut streams) = (BTreeMap::new(), Vec::new());
        let mut at = 0;
        while let Some(next) = find(&self.data[at..], b"obj") {
            let word = at + next;
            at = word + 3;
            if self.data[..word].ends_with(b"end") { continue; }
            // Back over the two numbers.
            let back = |mut at: usize| {
                let end = { while at > 0 && blank(self.data[at - 1]) { at -= 1; } at };
                while at > 0 && self.data[at - 1].is_ascii_digit() && end - at < 10 { at -= 1; }
                (at < end).then_some(at)
            };
            let Some(from) = back(word).filter(|&at| at > 0 && blank(self.data[at - 1])).and_then(back) else { continue };
            let mut reader = Reader::new(&self.data, from);
            let Some((number, _)) = heading(&mut reader) else { continue };
            if found.len() >= OBJECTS { break; }
            found.insert(number, Lies::At(from as u32));
            if let Some(Ok(Value::Dict(dict))) = reader.value() {
                if dict.get("Type").is("ObjStm") { streams.push(number); }
                // The words within a stream's data are no headings.
                if let (Some(len), Some(Token::Word(b"stream"))) = (dict.get("Length").count(), reader.clone().token()) {
                    let end = reader.at.saturating_add(len);
                    if self.data.get(end..).is_some_and(|rest| find(&rest[..rest.len().min(64)], b"endstream").is_some()) { at = end; }
                }
            }
        }
        for number in streams {
            let Some(value) = self.at(number, found[&number]) else { continue };
            let Some(stream) = value.stream() else { continue };
            let count = self.get(&stream.dict, "N").count().unwrap_or(0).min(OBJECTS);
            let data = self.unpacked(stream, HELD).data;
            let mut reader = Reader::new(&data, 0);
            for nth in 0..count {
                let (Some(Token::Number(own)), Some(Token::Number(_))) = (reader.token(), reader.token()) else { break };
                if found.len() < OBJECTS { found.entry(own as u32).or_insert(Lies::In(number, nth as u32)); }
            }
        }
        found
    }

    /// Every object the file has, by its tables or, where they are of no use, by a search.
    pub fn numbers(&self) -> Vec<u32> {
        let mut all: BTreeSet<u32> = self.table.iter().filter(|one| *one.1 != Lies::Nowhere).map(|one| *one.0).collect();
        all.extend(self.found.get_or_init(|| self.search()).keys());
        all.into_iter().collect()
    }

    // The trailer of a file whose tables are lost: the last one with a root, or a root that is found.
    fn any_trailer(&self) -> Dict {
        let mut end = self.data.len();
        let mut all = Dict::default();
        while let Some(at) = rfind(&self.data[..end], b"trailer") {
            end = at;
            if let Some(Ok(Value::Dict(dict))) = Reader::new(&self.data, at + 7).value() { if self.value(dict.get("Root")).dict().is_some() { return (*dict).clone(); } }
        }
        let found = self.found.get_or_init(|| self.search());
        for (&number, &lies) in found {
            let Some(value) = self.at(number, lies) else { continue };
            let Some(dict) = value.dict() else { continue };
            // A table of the new kind has the trailer in it.
            if dict.get("Type").is("XRef") && self.value(dict.get("Root")).dict().is_some() { return dict.clone(); }
            if dict.get("Type").is("Catalog") { all = Dict(alloc::vec![(b"Root"[..].into(), Value::Object(number))]); }
        }
        all
    }
}

// Where the file's mark is.
fn mark(data: &[u8]) -> Option<usize> { find(&data[..data.len().min(1024 + 5)], b"%PDF-") }

// The heading of an object: its number and its age.
fn heading(reader: &mut Reader) -> Option<(u32, u16)> {
    let (Token::Number(number), Token::Number(age)) = (reader.token()?, reader.token()?) else { return None };
    reader.skip();
    // What follows may be stuck to it: `obj<<` is two tokens, `obj5` one.
    if !reader.data[reader.at..].starts_with(b"obj") || !(0.0..=u32::MAX as f64).contains(&number) { return None; }
    reader.at += 3;
    Some((number as u32, age as u16))
}

pub fn find(data: &[u8], what: &[u8]) -> Option<usize> {
    let mut at = 0;
    while let Some(n) = data[at..].iter().position(|&b| b == what[0]) { at += n; if data[at..].starts_with(what) { return Some(at); } at += 1; }
    None
}
fn rfind(data: &[u8], what: &[u8]) -> Option<usize> { (0..data.len().checked_sub(what.len())? + 1).rev().find(|&at| data[at..].starts_with(what)) }
