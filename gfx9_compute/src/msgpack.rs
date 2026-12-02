//! A reader of the MessagePack subset AMDGPU code objects' metadata notes use (178-DRV-0128): maps, arrays, strings,
//! integers, booleans, nil, floats and binary skipped. Written from the MessagePack specification
//! (github.com/msgpack/msgpack/blob/master/spec.md); bounds are checked at every byte, nothing is allocated.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item<'a> { Map(u32), Array(u32), Str(&'a str), Uint(u64), Int(i64), Bool(bool), Nil, Float(f64), Bin(&'a [u8]) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MsgError { Truncated, Reserved, NotUtf8, TooDeep }

/// How deep `skip` goes before it refuses: the metadata nests four levels.
const DEPTH: u32 = 16;

pub struct Reader<'a> { data: &'a [u8], pos: usize }

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self { Self { data, pos: 0 } }
    pub fn position(&self) -> usize { self.pos }

    fn take(&mut self, n: usize) -> Result<&'a [u8], MsgError> {
        let end = self.pos.checked_add(n).ok_or(MsgError::Truncated)?;
        let s = self.data.get(self.pos..end).ok_or(MsgError::Truncated)?;
        self.pos = end;
        Ok(s)
    }
    fn be(&mut self, n: usize) -> Result<u64, MsgError> { Ok(self.take(n)?.iter().fold(0u64, |a, &b| (a << 8) | b as u64)) }
    fn text(&mut self, n: usize) -> Result<Item<'a>, MsgError> {
        core::str::from_utf8(self.take(n)?).map(Item::Str).map_err(|_| MsgError::NotUtf8)
    }

    /// The next item; a map's or array's elements follow it.
    pub fn next(&mut self) -> Result<Item<'a>, MsgError> {
        let b = self.take(1)?[0];
        Ok(match b {
            0x00..=0x7F => Item::Uint(b as u64),
            0x80..=0x8F => Item::Map((b & 0x0F) as u32),
            0x90..=0x9F => Item::Array((b & 0x0F) as u32),
            0xA0..=0xBF => return self.text((b & 0x1F) as usize),
            0xC0 => Item::Nil,
            0xC1 => return Err(MsgError::Reserved),
            0xC2 => Item::Bool(false),
            0xC3 => Item::Bool(true),
            0xC4 => { let n = self.be(1)? as usize; Item::Bin(self.take(n)?) }
            0xC5 => { let n = self.be(2)? as usize; Item::Bin(self.take(n)?) }
            0xC6 => { let n = self.be(4)? as usize; Item::Bin(self.take(n)?) }
            0xC7..=0xC9 | 0xD4..=0xD8 => {
                // ext: a length (or fixed size), a type byte, the data; skipped as binary
                let n = match b { 0xC7 => self.be(1)? as usize, 0xC8 => self.be(2)? as usize, 0xC9 => self.be(4)? as usize, _ => 1 << (b - 0xD4) };
                self.take(1)?;
                Item::Bin(self.take(n)?)
            }
            0xCA => Item::Float(f32::from_bits(self.be(4)? as u32) as f64),
            0xCB => Item::Float(f64::from_bits(self.be(8)?)),
            0xCC => Item::Uint(self.be(1)?),
            0xCD => Item::Uint(self.be(2)?),
            0xCE => Item::Uint(self.be(4)?),
            0xCF => Item::Uint(self.be(8)?),
            0xD0 => Item::Int(self.be(1)? as u8 as i8 as i64),
            0xD1 => Item::Int(self.be(2)? as u16 as i16 as i64),
            0xD2 => Item::Int(self.be(4)? as u32 as i32 as i64),
            0xD3 => Item::Int(self.be(8)? as i64),
            0xD9 => { let n = self.be(1)? as usize; return self.text(n); }
            0xDA => { let n = self.be(2)? as usize; return self.text(n); }
            0xDB => { let n = self.be(4)? as usize; return self.text(n); }
            0xDC => Item::Array(self.be(2)? as u32),
            0xDD => Item::Array(self.be(4)? as u32),
            0xDE => Item::Map(self.be(2)? as u32),
            0xDF => Item::Map(self.be(4)? as u32),
            0xE0..=0xFF => Item::Int(b as i8 as i64),
        })
    }

    /// Skips one value, a map's or array's elements with it.
    pub fn skip(&mut self) -> Result<(), MsgError> { self.skip_at(0) }
    fn skip_at(&mut self, depth: u32) -> Result<(), MsgError> {
        if depth > DEPTH { return Err(MsgError::TooDeep); }
        match self.next()? {
            Item::Map(n) => { for _ in 0..n as u64 * 2 { self.skip_at(depth + 1)?; } }
            Item::Array(n) => { for _ in 0..n { self.skip_at(depth + 1)?; } }
            _ => {}
        }
        Ok(())
    }
}
