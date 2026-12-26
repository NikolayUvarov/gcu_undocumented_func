//! A file shown as bytes (257-APP-0310): rows of them in hexadecimal with the characters they are beside them, and what the
//! keys do there. The text is the same one, with its undo, its searches and its saving.
use crate::buffer::{Refused, LIMIT};
use crate::document::{Changed, Document};
use crate::regex::hexadecimal;
use crate::tui::{Grid, Rect, Style, Theme};
use alloc::format;
use alloc::vec::Vec;

/// Bytes at the start of a file among which a zero says that it is not a text.
const HEAD: usize = 4 << 10;
/// Whether the start of a file has a zero, where a text would have none.
pub fn binary(bytes: &[u8]) -> bool { bytes[..bytes.len().min(HEAD)].contains(&0) }
const DIGITS: &[u8; 16] = b"0123456789ABCDEF";

/// How a row lies: how many bytes, the digits of its offset, and the columns where its bytes and its characters begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row { bytes: usize, offset: usize, first: usize, letters: usize }

impl Row {
    // As many bytes as `width` has room for, their offset with eight digits or as few as a text of `len` bytes needs.
    fn new(width: usize, len: usize) -> Self {
        let need = if len > 0xFF_FFFF { 8 } else if len > 0xFFFF { 6 } else { 4 };
        let row = |bytes: usize, offset: usize| Self { bytes, offset, first: offset + 2, letters: offset + 2 + 3 * bytes + 1 + (bytes == 16) as usize };
        let fits = [16, 8, 4, 2, 1].into_iter().flat_map(|bytes| [8, 6, 4].map(|offset| row(bytes, offset))).find(|row| row.offset >= need && row.letters + row.bytes <= width);
        fits.unwrap_or(row(1, need))
    }
    // The column of the digits of the byte `index` in the row: there is a gap in the middle of sixteen.
    fn column(&self, index: usize) -> usize { self.first + 3 * index + (self.bytes == 16 && index >= 8) as usize }
    // The byte at a column, whether its second digit is there, and whether it is among the characters.
    fn at(&self, x: usize) -> (usize, bool, bool) {
        if x >= self.letters { return ((x - self.letters).min(self.bytes - 1), false, true); }
        let index = (0..self.bytes).rev().find(|&index| x >= self.column(index)).unwrap_or(0);
        (index, x == self.column(index) + 1, false)
    }
}

/// The bytes shown in place of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex {
    /// The first byte in sight.
    pub top: usize,
    /// Whether the keys go to the characters, not to the digits.
    pub letters: bool,
    // The byte whose second digit is next.
    half: Option<usize>,
    row: Row, // as it was last drawn
}

impl Hex {
    pub(crate) fn new(top: usize, len: usize) -> Self { Self { top, letters: false, half: None, row: Row::new(80, len) } }
    /// The rows in sight move with the cursor.
    pub(crate) fn page(&mut self, rows: isize) { self.top = self.top.saturating_add_signed(rows * self.row.bytes as isize); }
}

/// Where a key goes among the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move { Left, Right, Rows(isize), Eight(bool), Home, End }

impl Document {
    /// Whether it has a zero where a text would have none.
    pub(crate) fn binary(&self) -> bool { let mut head = [0; HEAD]; let got = self.buffer.read(0, &mut head); binary(&head[..got]) }

    // Shows what is edited as bytes, or as a text.
    pub(crate) fn view_bytes(&mut self, bytes: bool) {
        self.alone();
        if bytes { self.hex = Some(Hex::new(self.first(), self.buffer.len())); return; }
        if let Some(hex) = self.hex.take() { self.show_from(hex.top.min(self.buffer.len())); self.left = 0; }
        self.settle();
    }
    /// The next digit is a byte's first one.
    pub(crate) fn begin_byte(&mut self) { if let Some(hex) = &mut self.hex { hex.half = None; } }
    /// Whether the cursor is at a byte's second digit.
    pub fn half(&self) -> bool { self.hex.is_some_and(|hex| hex.half == Some(self.cursor)) && self.cursor < self.buffer.len() }

    // The start of the character, or of the CR LF, that `at` is inside of.
    pub(crate) fn character(&self, at: usize) -> usize {
        for back in 1..=3.min(at) { if self.buffer.char_at(at - back).is_some_and(|(_, len)| len > back) { return at - back; } }
        if at > 0 && self.buffer.byte(at) == Some(b'\n') && self.buffer.byte(at - 1) == Some(b'\r') { at - 1 } else { at }
    }
    /// The one cursor and its selection at whole characters, as a text has them.
    pub(crate) fn settle(&mut self) {
        let Some((from, to)) = self.selection() else { (self.cursor, self.anchor) = (self.character(self.cursor), None); return };
        let (from, last) = (self.character(from), self.character(to));
        let to = if last == to { to } else { self.right(last) };
        if self.anchor < Some(self.cursor) { self.stand(to, Some(from)); } else { self.stand(from, Some(to)); }
    }

    pub fn step(&mut self, to: Move, select: bool) {
        let Some(hex) = self.hex else { return };
        let (at, len, row) = (self.cursor, self.buffer.len(), hex.row.bytes);
        let to = match to {
            Move::Left if self.half() && !select => at,
            Move::Left => match self.selection() { Some((start, _)) if !select => start, _ => at.saturating_sub(1) },
            Move::Right => match self.selection() { Some((_, end)) if !select => end, _ => at + 1 },
            Move::Rows(rows) if rows < 0 => { let far = rows.unsigned_abs() * row; if at >= far { at - far } else { at % row } }
            Move::Rows(rows) => {
                // As far as the last row, and to the end from what is over it.
                let (far, last) = (at + rows as usize * row, len / row * row + at % row);
                if far <= len { far } else { last.min(len).max(at) }
            }
            Move::Eight(true) => at / 8 * 8 + 8,
            Move::Eight(false) => at.saturating_sub(1) / 8 * 8,
            Move::Home => at / row * row,
            // To the row's last byte; selecting, past it.
            Move::End => at / row * row + row - !select as usize,
        };
        self.move_to(to, select);
    }

    // What is typed goes over what is there, or in between it and in place of the selection with `insert`: from where to where.
    fn over(&mut self, len: usize, insert: bool) -> (usize, usize) {
        let (start, end) = self.selection().unwrap_or((self.cursor, self.cursor));
        if start < end { self.buffer.close_group(); }
        (start, if insert { end } else { (start + len).min(self.buffer.len()) })
    }

    /// A digit typed: a byte's first one, then its second.
    pub fn type_digit(&mut self, digit: u8, insert: bool) -> Changed {
        self.writable()?;
        let at = self.cursor;
        if let (true, Some(byte)) = (self.half(), self.buffer.byte(at)) {
            self.buffer.put(at, at + 1, &[byte & 0xF0 | digit], [at, at + 1], true)?;
            self.stand(at + 1, None);
            self.begin_byte();
            return Ok(());
        }
        let (start, end) = self.over(1, insert);
        let low = if insert { 0 } else { self.buffer.byte(start).unwrap_or(0) & 0x0F };
        self.buffer.put(start, end, &[digit << 4 | low], [start, start], true)?;
        self.stand(start, None);
        if let Some(hex) = &mut self.hex { hex.half = Some(start); }
        Ok(())
    }

    /// Bytes put at the cursor: a character typed, or several bytes at once.
    pub fn put_bytes(&mut self, bytes: &[u8], insert: bool, typing: bool) -> Changed {
        self.writable()?;
        if bytes.is_empty() { return Ok(()); }
        if !typing { self.buffer.close_group(); }
        let (start, end) = self.over(bytes.len(), insert);
        self.buffer.put(start, end, bytes, [start, start + bytes.len()], typing)?;
        self.stand(start + bytes.len(), None);
        self.begin_byte();
        Ok(())
    }
    /// What was copied, among the characters as it is, among the digits as it is read there.
    pub fn paste_bytes(&mut self, text: &[u8], insert: bool) -> Changed {
        if self.hex.is_some_and(|hex| hex.letters) { return self.put_bytes(text, insert, false); }
        let bytes = core::str::from_utf8(text).ok().and_then(|text| hexadecimal(text).ok()).and_then(|bytes| bytes.into_iter().collect::<Option<Vec<u8>>>()).ok_or(Refused::NotBytes)?;
        self.put_bytes(&bytes, insert, false)
    }
    /// The selected bytes: as they are among the characters, among the digits written with them, sixteen in a line.
    pub fn copied_bytes(&self) -> Result<Vec<u8>, Refused> {
        let Some((start, end)) = self.selection() else { return Ok(Vec::new()) };
        if self.hex.is_some_and(|hex| hex.letters) { return self.buffer.taken(start, end); }
        if (end - start) * 3 > LIMIT { return Err(Refused::TooMuch); }
        let (bytes, mut out) = (self.buffer.taken(start, end)?, Vec::new());
        out.try_reserve_exact(bytes.len() * 3).map_err(|_| Refused::NoMemory)?;
        for (index, byte) in bytes.iter().enumerate() {
            if index > 0 { out.push(if index % 16 == 0 { b'\n' } else { b' ' }); }
            out.extend([DIGITS[(byte >> 4) as usize], DIGITS[(byte & 15) as usize]]);
        }
        Ok(out)
    }

    /// The selection goes; without one the byte before the cursor, or where bytes are written over the cursor steps back.
    pub fn back_byte(&mut self, insert: bool) -> Changed {
        let half = self.half();
        if self.selection().is_none() && !insert { if half { self.begin_byte(); } else { self.step(Move::Left, false); } return Ok(()); }
        let at = self.cursor;
        self.take_byte(if half { at } else { at.wrapping_sub(1) })
    }
    /// The selection goes, or the byte at the cursor.
    pub fn delete_byte(&mut self) -> Changed { self.take_byte(self.cursor) }
    fn take_byte(&mut self, at: usize) -> Changed {
        self.writable()?;
        if !self.delete_selection()? && at < self.buffer.len() { self.buffer.delete(at, at + 1, true)?; self.stand(at, None); }
        self.begin_byte();
        Ok(())
    }

    /// The cursor to the byte shown at a cell of the pane; with `select` what is between is selected.
    pub fn press(&mut self, x: usize, y: usize, select: bool) {
        let Some(hex) = self.hex else { return };
        let (index, second, letters) = hex.row.at(x);
        let at = (hex.top + y * hex.row.bytes + index).min(self.buffer.len());
        self.move_to(at, select);
        if select { return; }
        if let Some(hex) = &mut self.hex { hex.letters = letters; hex.half = (second && at < self.buffer.len()).then_some(at); }
    }

    /// Where the cursor is and what is there, for the status line.
    pub(crate) fn byte_text(&self) -> alloc::string::String {
        match self.buffer.byte(self.cursor) { Some(byte) => format!("0x{:X}: {}", self.cursor, byte), None => format!("0x{:X}: the end", self.cursor) }
    }

    /// Draws the rows around the cursor; returns the cell the cursor is in.
    pub(crate) fn draw_bytes(&mut self, grid: &mut Grid, area: Rect, active: bool, theme: &Theme) -> (usize, usize) {
        let (cursor, len, half) = (self.cursor, self.buffer.len(), self.half());
        let Some(hex) = &mut self.hex else { return (area.x, area.y) };
        let row = Row::new(area.w, len);
        let own = cursor / row.bytes * row.bytes;
        // The cursor stays in sight.
        let top = (hex.top / row.bytes * row.bytes).min(own).max((own + row.bytes).saturating_sub(area.h.max(1) * row.bytes));
        (hex.top, hex.row) = (top, row);
        let letters = hex.letters;
        // Of a Russian code page each byte has a character.
        let charset = self.buffer.form().charset;
        let letter = |byte: u8| if (0x20..0x7F).contains(&byte) { byte as char } else { charset.letter(byte).filter(|ch| *ch > '\u{A0}').unwrap_or('·') };
        let mut bytes = alloc::vec![0; area.h * row.bytes];
        let got = self.buffer.read(top, &mut bytes);
        let (from, to) = self.selection().unwrap_or((0, 0));
        let chosen = |at: usize| at >= from && at < to;
        let twin = Style::new(theme.panel.bg, theme.accent.fg);
        let mut put = |x: usize, y: usize, ch: char, style: Style| if x < area.w { grid.put(area.x + x, area.y + y, ch, style); };
        for y in 0..area.h {
            let start = top + y * row.bytes;
            // An empty row after the last byte only for the cursor.
            if start > len || start == len && start != own { break; }
            for (x, digit) in (0..row.offset).rev().enumerate() { put(x, y, DIGITS[start >> (4 * digit) & 15] as char, theme.dim); }
            put(row.offset, y, ':', theme.dim);
            for index in 0..row.bytes {
                let (at, x) = (start + index, row.column(index));
                // What the keys go to has the cursor, the same byte on the other side is marked.
                let marked = active && at == cursor;
                let Some(&byte) = bytes[..got].get(at - top) else {
                    if marked { put(if letters { x } else { row.letters + index }, y, ' ', twin); if letters { put(x + 1, y, ' ', twin); } }
                    break;
                };
                let style = if chosen(at) { theme.selected } else if byte == 0 { theme.dim } else { theme.panel };
                let digits = if marked && letters { twin } else { style };
                put(x, y, DIGITS[(byte >> 4) as usize] as char, digits);
                put(x + 1, y, DIGITS[(byte & 15) as usize] as char, digits);
                if chosen(at) && chosen(at + 1) && index + 1 < row.bytes { for x in x + 2..row.column(index + 1) { put(x, y, ' ', theme.selected); } }
                put(row.letters + index, y, letter(byte), if marked && !letters { twin } else { style });
            }
        }
        let index = cursor - own;
        let x = if letters { row.letters + index } else { row.column(index) + half as usize };
        (area.x + x.min(area.w.max(1) - 1), area.y + (own - top) / row.bytes)
    }
}
