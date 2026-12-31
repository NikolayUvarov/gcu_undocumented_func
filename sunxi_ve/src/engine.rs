// The JPEG path of Allwinner's video engine as the A733 has it (hwdocs/a733-ve.md, 205-DRV-0186): a picture's headers as the
// engine takes them, and the registers that start it and tell how it ended. No system calls: tests/sunxi_ve_host.rs runs it
// on a model engine.
use mind::jpeg::{AC_CHROMA, AC_LUMA, DC_CHROMA, DC_LUMA};

/// The largest picture: what the pool holds two planes of.
pub const MAX_WIDTH: usize = 1920;
pub const MAX_HEIGHT: usize = 1088;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not a picture: the bytes contradict themselves.
    Malformed(&'static str),
    /// A picture the engine does not decode; another decoder may.
    Unsupported(&'static str),
}
use Refused::{Malformed, Unsupported};

/// How a picture's chroma is sampled, as +0x11B names it. The others were not made out, or do not finish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sampling { Two = 0, TwoAcross = 2 }
impl Sampling {
    // The picture's points an MCU is wide and tall.
    fn mcu(self) -> (usize, usize) { match self { Sampling::Two => (16, 16), Sampling::TwoAcross => (16, 8) } }
}

#[derive(Clone, Copy)]
struct Table { counts: [u8; 16], symbols: [u8; 256] }
impl Table {
    const NONE: Table = Table { counts: [0; 16], symbols: [0; 256] };
    fn of((counts, symbols): ([u8; 16], &[u8])) -> Table {
        let mut table = Table { counts, ..Table::NONE };
        table.symbols[..symbols.len()].copy_from_slice(symbols);
        table
    }
    fn given(&self) -> bool { self.counts.iter().any(|&n| n != 0) }
}

/// What the engine needs of a picture. `scan`: where its coded data begins; it ends with the picture's bytes.
pub struct Picture { pub width: usize, pub height: usize, pub sampling: Sampling, quant: [[u8; 64]; 2], tables: [Table; 4], restart: u16, pub scan: usize }

impl Picture {
    pub fn mcus(&self) -> (usize, usize) { let (w, h) = self.sampling.mcu(); (self.width.div_ceil(w), self.height.div_ceil(h)) }
    /// The planes' line in bytes and their lines: the engine writes whole blocks of 16 by 16.
    pub fn planes(&self) -> (usize, usize) { (self.width.next_multiple_of(16), self.height.next_multiple_of(16)) }
    /// The chroma plane's lines: half the luma's for 4:2:0, as many for 4:2:2.
    pub fn chroma_lines(&self) -> usize { let lines = self.planes().1; if self.sampling == Sampling::Two { lines / 2 } else { lines } }
    /// The bytes of both planes.
    pub fn bytes(&self) -> usize { self.planes().0 * (self.planes().1 + self.chroma_lines()) }
    /// The microseconds a picture of `bytes` takes at 600 MHz, about: 0.16 a block of 8 by 8, and 0.01 a byte.
    pub fn micros(&self, bytes: usize) -> u32 { let ((w, lines), chroma) = (self.planes(), self.chroma_lines()); (w * (lines + chroma) / 400 + bytes / 100) as u32 }
}

fn word(b: &[u8]) -> usize { u16::from_be_bytes([b[0], b[1]]) as usize }

/// Reads the headers of `data`, any bytes. What the engine is told is checked here: nothing else bounds its tables.
pub fn parse(data: &[u8]) -> Result<Picture, Refused> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) { return Err(Malformed("not a JPEG")); }
    let mut quant: [Option<[u8; 64]>; 4] = [None; 4];
    let mut tables = [[Table::NONE; 4]; 2]; // DC, then AC
    let mut frame: Option<(usize, usize, [(u8, u8, u8); 3])> = None;
    let (mut restart, mut at) = (0u16, 2);
    loop {
        while data.get(at) == Some(&0xFF) && data.get(at + 1) == Some(&0xFF) { at += 1; }
        let head = data.get(at..at + 4).ok_or(Malformed("no scan"))?;
        let (marker, length) = (head[1], word(&head[2..]));
        if head[0] != 0xFF || marker == 0xD9 || length < 2 { return Err(Malformed("no segment where one belongs")); }
        let body = data.get(at + 4..at + 2 + length).ok_or(Malformed("a segment cut short"))?;
        at += 2 + length;
        match marker {
            0xDB => {
                let mut rest = body;
                while let Some((&what, after)) = rest.split_first() {
                    if what >> 4 != 0 { return Err(Unsupported("quantizers of 16 bits")); }
                    let (steps, next) = after.split_first_chunk::<64>().ok_or(Malformed("a short quantization table"))?;
                    quant[(what & 3) as usize] = Some(*steps);
                    rest = next;
                }
            }
            0xC4 => {
                let mut rest = body;
                while let Some((&what, after)) = rest.split_first() {
                    let (counts, after) = after.split_first_chunk::<16>().ok_or(Malformed("a short Huffman table"))?;
                    let count: usize = counts.iter().map(|&n| n as usize).sum();
                    // The codes of each length and those the longer ones leave: never more than there are.
                    let left = counts.iter().fold(1i32, |left, &n| if left < 0 { left } else { left * 2 - n as i32 });
                    if count == 0 || count > 256 || left < 0 { return Err(Malformed("a Huffman table of too many codes")); }
                    let (symbols, next) = after.split_at_checked(count).ok_or(Malformed("a short Huffman table"))?;
                    let class = (what >> 4 & 1) as usize;
                    // As libjpeg refuses them: a DC difference has at most 11 bits, an AC value at most 10.
                    if symbols.iter().any(|&s| if class == 0 { s > 11 } else { s & 15 > 10 }) { return Err(Malformed("a Huffman table of values that are too long")); }
                    tables[class][(what & 3) as usize] = Table::of((*counts, symbols));
                    rest = next;
                }
            }
            0xC0 | 0xC1 => {
                if frame.is_some() || body.len() < 6 { return Err(Malformed("a bad frame header")); }
                if body[0] != 8 { return Err(Unsupported("samples that are not 8 bits")); }
                if body[5] != 3 { return Err(Unsupported("not three components")); }
                let of = body.get(6..15).ok_or(Malformed("a short frame header"))?;
                frame = Some((word(&body[3..]), word(&body[1..]), core::array::from_fn(|i| (of[3 * i], of[3 * i + 1], of[3 * i + 2] & 3))));
            }
            0xC2 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err(Unsupported("not a baseline picture")),
            0xDD => restart = word(body.get(..2).ok_or(Malformed("a short restart interval"))?) as u16,
            0xDA => break scan(data, at, body, frame, quant, tables, restart),
            _ => {}
        }
    }
}

type Frame = (usize, usize, [(u8, u8, u8); 3]);
fn scan(data: &[u8], at: usize, body: &[u8], frame: Option<Frame>, quant: [Option<[u8; 64]>; 4], mut tables: [[Table; 4]; 2], restart: u16) -> Result<Picture, Refused> {
    let (width, height, parts) = frame.ok_or(Malformed("a scan before the frame header"))?;
    if width == 0 || height == 0 { return Err(Malformed("a picture without a size")); }
    if width > MAX_WIDTH || height > MAX_HEIGHT { return Err(Unsupported("too large a picture")); }
    if body.first() != Some(&3) { return Err(Unsupported("a picture of several scans")); }
    let named = body.get(1..7).ok_or(Malformed("a short scan header"))?;
    // In the frame's order, as an MCU has them.
    if (0..3).any(|i| named[2 * i] != parts[i].0) { return Err(Unsupported("components in another order")); }
    let sampling = match (parts[0].1, parts[1].1, parts[2].1) { (0x22, 0x11, 0x11) => Sampling::Two, (0x21, 0x11, 0x11) => Sampling::TwoAcross, _ => return Err(Unsupported("another sampling")) };
    // A picture without tables takes the standard ones, 0 for luma and 1 for chroma (Annex K.3), as a UVC camera's may.
    for (class, standard) in [(0, [DC_LUMA, DC_CHROMA]), (1, [AC_LUMA, AC_CHROMA])] {
        for (table, standard) in tables[class].iter_mut().zip(standard) { if !table.given() { *table = Table::of(standard); } }
    }
    let of = |i: usize| ((named[2 * i + 1] >> 4 & 3) as usize, (named[2 * i + 1] & 3) as usize, parts[i].2 as usize);
    // The engine has one set for both chroma components.
    let same = |a: &Table, b: &Table| a.counts == b.counts && a.symbols == b.symbols;
    let ((dc, ac, q), (dc1, ac1, q1), (dc2, ac2, q2)) = (of(0), of(1), of(2));
    if q1 != q2 && quant[q1] != quant[q2] || !same(&tables[0][dc1], &tables[0][dc2]) || !same(&tables[1][ac1], &tables[1][ac2]) { return Err(Unsupported("other tables for Cb than for Cr")); }
    let chosen = [tables[0][dc], tables[1][ac], tables[0][dc1], tables[1][ac1]];
    if !chosen.iter().all(Table::given) { return Err(Malformed("a missing Huffman table")); }
    let missing = Malformed("a missing quantization table");
    if at >= data.len() { return Err(Malformed("no coded data")); }
    Ok(Picture { width, height, sampling, quant: [quant[q].ok_or(missing)?, quant[q1].ok_or(missing)?], tables: chosen, restart, scan: at })
}

/// The engine's registers. Two of them take a byte, as the vendor's driver writes them.
pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn write_byte(&mut self, offset: usize, value: u8);
}

const SELECT: usize = 0x000;
const RESET: usize = 0x004;
const CONTROL: usize = 0x114;
const START: usize = 0x118;
const KIND: usize = 0x11B;
const STATUS: usize = 0x11C;
const ERROR: usize = 0x1C4;
// Engine 0 is the MPEG and JPEG one, 7 none; the rest as the vendor's driver leaves it.
const JPEG: u32 = 0xC013_0400;
const NONE: u32 = 7;
const RESET_PULSE: u32 = 1 << 16;
// Write the second output, not the first, and interrupt on every end.
const TO_SECOND: u32 = 1 << 8 | 1 << 7;
const INTERRUPTS: u32 = 0x7C;
const DONE: u32 = 1;
const FAILED: u32 = 2;
const WANTS_DATA: u32 = 4;
const ENDS: u32 = 0xF;
/// The identity words, +0x0E0 and +0x0E4, of the A733's engine.
pub const IDENTITY: [(usize, u32); 2] = [(0x0E0, 0x00D3_3310), (0x0E4, 0x00E2_1320)];

/// Whether a picture is in work. With no engine selected the registers from +0x100 read a pattern, not the status.
pub fn working(regs: &mut impl Registers) -> bool { regs.read(SELECT) & 0xF == 0 && regs.read(STATUS) & (DONE | FAILED | WANTS_DATA) == 0 }

/// None selected and every engine reset, in the vendor's order. Never with a picture in work: the whole A733 hung when one
/// was stopped so (hwdocs/a733-ve.md). It frees an engine that is stuck, long after its picture's time.
pub fn reset(regs: &mut impl Registers) {
    if regs.read(SELECT) & 0xF == 0 { regs.write(CONTROL, 0); regs.write(STATUS, ENDS); }
    regs.write(SELECT, JPEG | NONE);
    let now = regs.read(RESET);
    regs.write(RESET, now | RESET_PULSE);
    regs.write(RESET, now & !RESET_PULSE);
}

/// Where a picture lies: device addresses below 4 GiB. `input`: the buffer of `room` bytes that holds the whole JPEG from
/// its start, on 16 bytes; `output`: the two planes, the chroma's right after the luma's.
#[derive(Clone, Copy, Debug)]
pub struct Place { pub input: u32, pub room: u32, pub output: u32 }

/// Starts the picture whose JPEG, `bytes` of it, lies in the input buffer.
pub fn start(regs: &mut impl Registers, picture: &Picture, bytes: usize, place: Place) {
    let ((stride, lines), (across, down)) = (picture.planes(), picture.mcus());
    let (stride, luma) = (stride as u32, (stride * lines) as u32);
    let strides = stride / 2 << 16 | stride;
    reset(regs);
    regs.write(SELECT, JPEG);
    regs.write(0x1C0, picture.restart as u32);
    regs.write_byte(KIND, (picture.sampling as u8) << 3 | 3);
    for (steps, which) in picture.quant.iter().zip([1 << 14, 0]) { for (i, &q) in steps.iter().enumerate() { regs.write(0x180, which | (i as u32) << 8 | q as u32); } }
    regs.write(0x1CC, place.output);
    regs.write(0x1D0, place.output + luma);
    regs.write(0x1B8, (down as u32 - 1) << 16 | (across as u32 - 1));
    regs.write(0x1D4, 0);
    regs.write(0x1E0, 0);
    tables(&picture.tables, |word| regs.write(0x1E4, word));
    regs.write(0x134, place.input + place.room - 1);
    regs.write(CONTROL, TO_SECOND);
    regs.write(0x0C4, luma / 4);
    regs.write(0x0C8, strides);
    regs.write(0x0CC, strides);
    regs.write(0x0EC, 0x44); // NV12, or NV16 for a chroma of full height
    regs.write(0x0E8, 1 << 30 | 1 << 29 | luma / 4);
    regs.write(STATUS, ENDS);
    regs.write(CONTROL, TO_SECOND | INTERRUPTS);
    regs.write(0x12C, picture.scan as u32 * 8);
    regs.write(0x130, (bytes - picture.scan) as u32 * 8);
    regs.write(0x128, 7 << 28 | place.input & 0x0FFF_FFF0 | place.input >> 28);
    regs.write_byte(START, 0x0E);
}

// The Huffman tables' 512 words: for each of the four the first code of every length and the place of its first symbol, then
// from 0x400 each one's symbols.
fn tables(tables: &[Table; 4], mut word: impl FnMut(u32)) {
    for table in tables {
        let last = table.counts.iter().rposition(|&n| n != 0).unwrap_or(0);
        let (mut code, mut place, mut firsts, mut places) = (0u32, 0u32, [0xFFFFu16; 16], [0u8; 16]);
        for (i, &n) in table.counts.iter().enumerate() {
            if i <= last { firsts[i] = code as u16; }
            places[i] = place.min(255) as u8;
            place += n as u32;
            code = (code + n as u32) << 1;
        }
        for pair in firsts.chunks_exact(2) { word(pair[0] as u32 | (pair[1] as u32) << 16); }
        for four in places.chunks_exact(4) { word(u32::from_le_bytes([four[0], four[1], four[2], four[3]])); }
        for _ in 0..4 { word(0); }
    }
    for _ in 4 * 16..256 { word(0); }
    for table in tables { for four in table.symbols.chunks_exact(4) { word(u32::from_le_bytes([four[0], four[1], four[2], four[3]])); } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End { Done, Damaged(u32) }

/// How the picture ended, or none while it goes on: the interrupts off and the status cleared, so that its line is let go.
pub fn ended(regs: &mut impl Registers) -> Option<End> {
    let status = regs.read(STATUS);
    if status & (DONE | FAILED | WANTS_DATA) == 0 { return None; }
    let error = regs.read(ERROR);
    regs.write(CONTROL, TO_SECOND);
    regs.write(STATUS, ENDS);
    regs.write(SELECT, JPEG | NONE);
    Some(if status & (DONE | FAILED | WANTS_DATA) == DONE { End::Done } else { End::Damaged(error) })
}
