//! The encodings of a text (266-APP-0274): UTF-8, UTF-16, and the three code pages Russian texts were written in, guessed
//! from the bytes and decoded. No system calls: tested on the host by tests/read_host.rs.
use alloc::string::String;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset { Utf8, Utf16Le, Utf16Be, Windows1251, Koi8R, Cp866 }

pub const ALL: [Charset; 6] = [Charset::Utf8, Charset::Utf16Le, Charset::Utf16Be, Charset::Windows1251, Charset::Koi8R, Charset::Cp866];
const PAGES: [Charset; 3] = [Charset::Windows1251, Charset::Koi8R, Charset::Cp866];

/// What a byte or a pair that stands for nothing is shown as.
const LOST: char = '\u{FFFD}';
/// The bytes a guess looks at, from the first that is not ASCII on.
const LOOKED: usize = 256 * 1024;

// The characters of the bytes from 0x80 on.
const WINDOWS_1251: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{FFFD}™љ›њќћџ\u{A0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{AD}®Ї°±Ііґµ¶·ё№є»јЅѕїАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмнопрстуфхцчшщъыьэюя";
const KOI8_R: &str = "─│┌┐└┘├┤┬┴┼▀▄█▌▐░▒▓⌠■∙√≈≤≥\u{A0}⌡°²·÷═║╒ё╓╔╕╖╗╘╙╚╛╜╝╞╟╠╡Ё╢╣╤╥╦╧╨╩╪╫╬©юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
const CP_866: &str = "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмноп░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀рстуфхцчшщъыьэюяЁёЄєЇїЎў°∙·√№¤■\u{A0}";

/// What a capital counts less than a small letter: a page's small letters are another's capitals.
const CAPITAL: i32 = 8;
/// How often each letter from а to я is met in Russian, in thousandths.
const OFTEN: [i32; 32] = [80, 16, 45, 17, 30, 85, 9, 17, 74, 12, 35, 44, 32, 67, 110, 28, 47, 55, 63, 26, 3, 10, 5, 14, 7, 4, 1, 19, 17, 3, 6, 20];

impl Charset {
    pub fn name(self) -> &'static str {
        match self {
            Charset::Utf8 => "UTF-8", Charset::Utf16Le => "UTF-16 LE", Charset::Utf16Be => "UTF-16 BE",
            Charset::Windows1251 => "Windows-1251", Charset::Koi8R => "KOI8-R", Charset::Cp866 => "CP866",
        }
    }
    pub fn named(name: &str) -> Option<Self> { ALL.into_iter().find(|charset| charset.name() == name) }
    /// The encoding a document names itself by, in the names in use.
    pub fn declared(name: &str) -> Option<Self> {
        let name: String = name.chars().filter(|ch| ch.is_ascii_alphanumeric()).map(|ch| ch.to_ascii_lowercase()).collect();
        Some(match name.as_str() {
            "utf8" => Charset::Utf8, "utf16" | "utf16le" => Charset::Utf16Le, "utf16be" => Charset::Utf16Be,
            "windows1251" | "win1251" | "cp1251" | "1251" => Charset::Windows1251, "koi8r" | "koi8" => Charset::Koi8R, "cp866" | "ibm866" | "dos866" | "866" => Charset::Cp866,
            _ => return None,
        })
    }

    /// The bytes a line's end is looked for in at a time.
    pub fn unit(self) -> usize { if matches!(self, Charset::Utf16Le | Charset::Utf16Be) { 2 } else { 1 } }

    fn page(self) -> Option<[char; 128]> {
        let text = match self { Charset::Windows1251 => WINDOWS_1251, Charset::Koi8R => KOI8_R, Charset::Cp866 => CP_866, _ => return None };
        let mut page = [LOST; 128];
        for (to, ch) in page.iter_mut().zip(text.chars()) { *to = ch; }
        Some(page)
    }

    pub fn decode(self, bytes: &[u8]) -> String {
        if let Some(page) = self.page() { return bytes.iter().map(|&b| if b < 0x80 { b as char } else { page[b as usize - 0x80] }).collect(); }
        let pair: fn([u8; 2]) -> u16 = match self { Charset::Utf16Le => u16::from_le_bytes, Charset::Utf16Be => u16::from_be_bytes, _ => return String::from(String::from_utf8_lossy(bytes)) };
        let mut text: String = char::decode_utf16(bytes.chunks_exact(2).map(|two| pair([two[0], two[1]]))).map(|ch| ch.unwrap_or(LOST)).collect();
        if bytes.len() % 2 != 0 { text.push(LOST); }
        text
    }
}

/// The bytes of a mark at the start that says the encoding.
pub fn mark(bytes: &[u8]) -> Option<(Charset, usize)> {
    match bytes {
        [0xEF, 0xBB, 0xBF, ..] => Some((Charset::Utf8, 3)),
        [0xFF, 0xFE, ..] => Some((Charset::Utf16Le, 2)),
        [0xFE, 0xFF, ..] => Some((Charset::Utf16Be, 2)),
        _ => None,
    }
}

/// The encoding `bytes` are most likely in.
pub fn guess(bytes: &[u8]) -> Charset {
    if let Some((charset, _)) = mark(bytes) { return charset; }
    // Without a mark UTF-16 is told by the zeros of its spaces and line ends.
    let start = &bytes[..bytes.len().min(4096)];
    let zeros = |odd: usize| start.iter().skip(odd).step_by(2).filter(|&&b| b == 0).count();
    let (even, odd) = (zeros(0), zeros(1));
    if even + odd > start.len() / 16 { return if odd >= even { Charset::Utf16Le } else { Charset::Utf16Be }; }
    let Some(first) = bytes.iter().position(|&b| b >= 0x80) else { return Charset::Utf8 };
    let looked = &bytes[first..bytes.len().min(first + LOOKED)];
    if is_utf8(looked) { return Charset::Utf8; }
    PAGES.into_iter().max_by_key(|page| (page.page().map_or(i64::MIN, |chars| likeness(looked, &chars)), core::cmp::Reverse(*page as u8))).unwrap_or(Charset::Utf8)
}

// UTF-8, or UTF-8 with a little damage: a code page gives next to no whole sequences.
fn is_utf8(mut bytes: &[u8]) -> bool {
    let (mut whole, mut broken) = (0usize, 0usize);
    loop {
        let (good, next) = match core::str::from_utf8(bytes) {
            Ok(text) => (text, None),
            Err(error) => {
                let (good, rest) = bytes.split_at(error.valid_up_to());
                // The last character may be cut by where the look ends.
                (core::str::from_utf8(good).unwrap_or(""), error.error_len().map(|n| &rest[n..]))
            }
        };
        whole += good.chars().filter(|ch| !ch.is_ascii()).count();
        let Some(next) = next else { return whole > broken * 10 };
        broken += 1;
        bytes = next;
    }
}

// How much `bytes` read by `page` look like Russian: its common letters, capitals only where a word begins.
fn likeness(bytes: &[u8], page: &[char; 128]) -> i64 {
    let (mut score, mut in_word) = (0i64, false);
    for &byte in bytes {
        let ch = if byte < 0x80 { byte as char } else { page[byte as usize - 0x80] };
        let worth = |of: char| OFTEN[(of as u32 - 'а' as u32) as usize];
        let (gain, letter) = match ch {
            'а'..='я' => (worth(ch), true),
            'ё' => (4, true),
            'А'..='Я' => (if in_word { -40 } else { worth(char::from_u32(ch as u32 + 32).unwrap_or('а')) - CAPITAL }, false),
            '«' | '»' | '—' | '–' | '…' | '№' | '\u{A0}' | '“' | '”' | '„' => (5, false),
            _ if byte < 0x80 => (0, false),
            _ => (-20, false),
        };
        score += gain as i64;
        in_word = letter;
    }
    score
}

