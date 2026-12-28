//! What the worker that reads a text and the program that shows it say to each other (266-APP-0337): the worker calls for
//! what it needs, two words at a time, and longer words lie in a room both have. The program takes nothing of it on trust.
//! No system calls: tested on the host by tests/read_host.rs.
use alloc::string::String;
use alloc::vec::Vec;
use mind::input::Pointer;

/// What a worker does: shows the texts read before, or reads the one it was given.
pub const SHELF: u64 = 0;
pub const TEXT: u64 = 1;
/// The room for words: a record of a text and what is told with it.
pub const ROOM: usize = 256 * 1024;

/// What words are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What { /** The log. */ Say, /** The window's title. */ Title, /** The record of the text. */ Record, /** The same, and it is the last one read. */ First, /** How pages look. */ Looks }

/// How a worker ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End { Closed, /** For the texts read before. */ Shelf, /** The text in a row of them is to be read. */ Take(usize), /** The text is none, for the reason in the room, so long. */ Refused(usize) }

/// What a worker calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// The next event, waited for so many milliseconds.
    Event(u32),
    /// The screen: its size, and the room its dots are drawn in.
    Screen,
    /// A part of it is to be seen: its left upper corner and its size.
    Show([u16; 4]),
    /// Words in the room, so many bytes.
    Words(What, usize),
    /// Whether a text is typed now.
    Types(bool),
    /// A text read before is forgotten, by its row.
    Forget(usize),
    End(End),
}

impl Call {
    pub fn words(self) -> [usize; 2] {
        match self {
            Self::Event(ms) => [ms as usize, 1],
            Self::Screen => [0, 2],
            Self::Show(part) => [part.iter().rev().fold(0, |word, &one| word << 16 | one as usize), 3],
            Self::Words(what, length) => [length, 4 | (what as usize) << 8],
            Self::Types(on) => [on as usize, 5],
            Self::Forget(row) => [row, 6],
            Self::End(End::Closed) => [0, 7],
            Self::End(End::Shelf) => [0, 8],
            Self::End(End::Take(row)) => [row, 9],
            Self::End(End::Refused(length)) => [length, 10],
        }
    }
    pub fn of([word, kind]: [usize; 2]) -> Option<Self> {
        let what = [What::Say, What::Title, What::Record, What::First, What::Looks].get(kind >> 8).copied();
        Some(match kind {
            1 => Self::Event(word.min(u32::MAX as usize) as u32),
            2 => Self::Screen,
            3 => Self::Show([0, 16, 32, 48].map(|bit| (word >> bit) as u16)),
            5 => Self::Types(word != 0),
            6 => Self::Forget(word),
            7 => Self::End(End::Closed),
            8 => Self::End(End::Shelf),
            9 => Self::End(End::Take(word)),
            10 => Self::End(End::Refused(word)),
            _ if kind & 0xFF == 4 => Self::Words(what?, word),
            _ => return None,
        })
    }
}

/// What a worker is told of the keys, the pointer and the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event { /** None came in the time given. */ Nothing, /** A key's event word. */ Key(usize), Pointer(Pointer), /** The screen has this size; the room for its dots comes with it. */ Sized(usize, usize) }

impl Event {
    pub fn words(self) -> [usize; 2] {
        match self {
            Self::Nothing => [0, 0],
            Self::Key(word) => [word, 1],
            // The place is a dot of the screen; how far the pointer moved is not told.
            Self::Pointer(p) => [p.x.min(0xFFFF) | p.y.min(0xFFFF) << 16 | (p.wheel.clamp(-0x7FFF, 0x7FFF) as u16 as usize) << 32 | (p.buttons as usize) << 48, 2],
            Self::Sized(width, height) => [width | height << 32, 3],
        }
    }
    pub fn of([word, kind]: [usize; 2]) -> Self {
        match kind {
            1 => Self::Key(word),
            2 => Self::Pointer(Pointer { buttons: (word >> 48) as u8, dx: 0, dy: 0, wheel: (word >> 32) as u16 as i16 as i32, across: 0, x: word & 0xFFFF, y: word >> 16 & 0xFFFF }),
            3 => Self::Sized(word & 0xFFFF_FFFF, word >> 32),
            _ => Self::Nothing,
        }
    }
}

/// Texts one after another, each after its length.
pub fn packed<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<u8> {
    let mut out = Vec::new();
    for text in texts { out.extend_from_slice(&(text.len() as u32).to_le_bytes()); out.extend_from_slice(text.as_bytes()); }
    out
}
/// They are read back as far as they go, `most` of them at most.
pub fn unpacked(mut bytes: &[u8], most: usize) -> Vec<String> {
    let mut texts = Vec::new();
    while let Some((length, rest)) = bytes.split_first_chunk::<4>().filter(|_| texts.len() < most) {
        let Some((text, rest)) = rest.split_at_checked(u32::from_le_bytes(*length) as usize) else { break };
        texts.push(String::from_utf8_lossy(text).into_owned());
        bytes = rest;
    }
    texts
}

/// Words from a worker as they may be shown: one line, so many characters at most.
pub fn line(words: &[u8], most: usize) -> String { String::from_utf8_lossy(words).chars().map(|ch| if ch.is_control() { ' ' } else { ch }).take(most).collect() }
