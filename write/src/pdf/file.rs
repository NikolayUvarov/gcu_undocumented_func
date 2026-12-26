//! The objects of a PDF file (ISO 32000-1, PDF 1.7) written one after another as they are made: small ones together in packed
//! streams, and at the end the list of where each is. No system calls: tested on the host by tests/write_pdf_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::deflate::Deflate;
use mind::md5::Md5;

/// Where the file goes, a part at a time.
pub type Sink<'a> = dyn FnMut(&[u8]) -> Result<(), String> + 'a;

/// What is held before it goes there, and how many objects a stream of them has at most.
const HELD: usize = 128 << 10;
const TOGETHER: usize = 200;

#[derive(Clone, Copy)]
enum Place { /** Nothing was written under this number. */ None, At(u32), In(u32, u16) }

pub struct File<'a> { sink: &'a mut Sink<'a>, out: Vec<u8>, at: u64, places: Vec<Place>, /** The small objects that wait: their numbers and where each begins. */ small: Vec<(u32, usize)>, text: String, sum: Md5 }

/// A stream of zlib (RFC 1950), as PDF files have them.
pub struct Packer { deflate: Deflate, out: Vec<u8>, sum: (u32, u32) }
impl Packer {
    pub fn new() -> Self { Self { deflate: Deflate::new(), out: alloc::vec![0x78, 0x9C], sum: (1, 0) } }
    pub fn write(&mut self, data: &[u8]) {
        // The sums stay below 2^32 for so many bytes.
        for part in data.chunks(5552) {
            for &byte in part { self.sum.0 += byte as u32; self.sum.1 += self.sum.0; }
            self.sum = (self.sum.0 % 65_521, self.sum.1 % 65_521);
        }
        self.deflate.write(data, &mut self.out);
    }
    pub fn finish(self) -> Vec<u8> {
        let Self { deflate, mut out, sum } = self;
        deflate.finish(&mut out);
        out.extend_from_slice(&(sum.1 << 16 | sum.0).to_be_bytes());
        out
    }
}

/// A text of the file: as it is if it is of plain letters, else in UTF-16.
pub fn words(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    if text.bytes().all(|b| (0x20..0x7F).contains(&b)) {
        out.push('(');
        for c in text.chars() { if matches!(c, '(' | ')' | '\\') { out.push('\\'); } out.push(c); }
        out.push(')');
    } else {
        out.push_str("<FEFF");
        for unit in text.encode_utf16() { out.push_str(&format!("{unit:04X}")); }
        out.push('>');
    }
    out
}

/// Some bytes as a string of the file.
pub fn bytes(all: &[u8]) -> String { let mut out = String::from("<"); for byte in all { out.push_str(&format!("{byte:02X}")); } out.push('>'); out }

/// A number told in parts of ten, a hundred or more: with as many places after its point, but no zeros at the end.
pub fn decimal(n: i64, places: usize) -> String {
    let (one, size) = (10u64.pow(places as u32), n.unsigned_abs());
    let mut out = String::new();
    if n < 0 { out.push('-'); }
    if size >= one || n == 0 { out.push_str(&format!("{}", size / one)); }
    if size % one != 0 { out.push('.'); out.push_str(format!("{:0places$}", size % one).trim_end_matches('0')); }
    out
}

impl<'a> File<'a> {
    pub fn new(sink: &'a mut Sink<'a>) -> Result<Self, String> {
        let mut file = Self { sink, out: Vec::new(), at: 0, places: alloc::vec![Place::None], small: Vec::new(), text: String::new(), sum: Md5::default() };
        // Four bytes that no text has tell that it is none.
        file.put(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(file)
    }

    fn put(&mut self, data: &[u8]) -> Result<(), String> {
        self.at += data.len() as u64;
        if self.at > u32::MAX as u64 { return Err(String::from("the file would be larger than 4 GiB")); }
        self.sum.update(data);
        // A large part goes there itself.
        if self.out.len() + data.len() > HELD { self.flush()?; if data.len() > HELD { return (self.sink)(data); } }
        self.out.extend_from_slice(data);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> { if !self.out.is_empty() { (self.sink)(&self.out)?; self.out.clear(); } Ok(()) }

    /// A number for an object that is written later.
    pub fn number(&mut self) -> u32 { self.places.push(Place::None); (self.places.len() - 1) as u32 }

    /// An object that is no stream.
    pub fn object(&mut self, number: u32, text: &str) -> Result<(), String> {
        self.small.push((number, self.text.len()));
        self.text.push_str(text);
        self.text.push('\n');
        if self.small.len() == TOGETHER || self.text.len() > HELD { self.together()?; }
        Ok(())
    }
    /// The same under a number of its own, which is given.
    pub fn new_object(&mut self, text: &str) -> Result<u32, String> { let number = self.number(); self.object(number, text)?; Ok(number) }

    fn together(&mut self) -> Result<(), String> {
        if self.small.is_empty() { return Ok(()); }
        let number = self.number();
        let mut head = String::new();
        for (nth, &(one, at)) in self.small.iter().enumerate() { head.push_str(&format!("{one} {at} ")); self.places[one as usize] = Place::In(number, nth as u16); }
        let (count, first) = (self.small.len(), head.len());
        self.small.clear();
        let text = core::mem::take(&mut self.text);
        self.stream(number, &format!("/Type/ObjStm/N {count}/First {first}"), &[head.as_bytes(), text.as_bytes()])
    }

    /// A stream, packed here; `entries`: what its dictionary says beside its length.
    pub fn stream(&mut self, number: u32, entries: &str, parts: &[&[u8]]) -> Result<(), String> {
        let mut packer = Packer::new();
        for part in parts { packer.write(part); }
        self.packed(number, &[entries, "/Filter/FlateDecode"].concat(), &[&packer.finish()])
    }
    /// A stream that is as it is to be.
    pub fn packed(&mut self, number: u32, entries: &str, parts: &[&[u8]]) -> Result<(), String> {
        self.places[number as usize] = Place::At(self.at as u32);
        self.put(format!("{number} 0 obj\n<<{entries}/Length {}>>\nstream\n", parts.iter().map(|part| part.len()).sum::<usize>()).as_bytes())?;
        for part in parts { self.put(part)?; }
        self.put(b"\nendstream\nendobj\n")
    }

    /// The end of the file; `entries`: its root and what it says of itself.
    pub fn finish(mut self, entries: &str) -> Result<u64, String> {
        self.together()?;
        let (number, at) = (self.number(), self.at);
        self.places[number as usize] = Place::At(at as u32);
        let mut list = Vec::with_capacity(7 * self.places.len());
        for place in &self.places {
            let (kind, one, two) = match *place { Place::None => (0, 0, 0xFFFF), Place::At(at) => (1, at, 0), Place::In(stream, nth) => (2, stream, nth) };
            list.push(kind);
            list.extend_from_slice(&u32::to_be_bytes(one));
            list.extend_from_slice(&u16::to_be_bytes(two));
        }
        let own = bytes(&self.sum.clone().finish());
        self.stream(number, &format!("/Type/XRef/Size {}/W[1 4 2]{entries}/ID[{own}{own}]", self.places.len()), &[&list])?;
        self.put(format!("startxref\n{at}\n%%EOF\n").as_bytes())?;
        self.flush()?;
        Ok(self.at)
    }
}
