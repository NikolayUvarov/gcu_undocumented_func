//! The encodings of a text (266-APP-0274): UTF-8, UTF-16, and the three code pages Russian texts were written in, guessed
//! from the bytes, decoded, and written again (257-APP-0322); the Western page only where it is named (258-APP-0353). No system calls: tested on the host by tests/read_host.rs and
//! tests/edit_host.rs.
use alloc::string::String;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charset { Utf8, Utf16Le, Utf16Be, Windows1251, Koi8R, Cp866, Windows1252 }

pub const ALL: [Charset; 7] = [Charset::Utf8, Charset::Utf16Le, Charset::Utf16Be, Charset::Windows1251, Charset::Koi8R, Charset::Cp866, Charset::Windows1252];
// Those a guess chooses from.
const PAGES: [Charset; 3] = [Charset::Windows1251, Charset::Koi8R, Charset::Cp866];

/// What a byte or a pair that stands for nothing is shown as.
const LOST: char = '\u{FFFD}';
/// The bytes a guess looks at, from the first that is not ASCII on.
const LOOKED: usize = 256 * 1024;

// The characters of the bytes from 0x80 on.
const WINDOWS_1251: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–—\u{FFFD}™љ›њќћџ\u{A0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{AD}®Ї°±Ііґµ¶·ё№є»јЅѕїАБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмнопрстуфхцчшщъыьэюя";
const WINDOWS_1252: &str = "€\u{FFFD}‚ƒ„…†‡ˆ‰Š‹Œ\u{FFFD}Ž\u{FFFD}\u{FFFD}‘’“”•–—˜™š›œ\u{FFFD}žŸ\u{A0}¡¢£¤¥¦§¨©ª«¬\u{AD}®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ";
const KOI8_R: &str = "─│┌┐└┘├┤┬┴┼▀▄█▌▐░▒▓⌠■∙√≈≤≥\u{A0}⌡°²·÷═║╒ё╓╔╕╖╗╘╙╚╛╜╝╞╟╠╡Ё╢╣╤╥╦╧╨╩╪╫╬©юабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ";
const CP_866: &str = "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдежзийклмноп░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀рстуфхцчшщъыьэюяЁёЄєЇїЎў°∙·√№¤■\u{A0}";

/// What a capital counts less than a small letter: a page's small letters are another's capitals.
const CAPITAL: i32 = 8;
/// What a character of a text in Russian is worth in `likeness`: 55 on average. In a hundred of them it is no less than the second
/// number, and Hebrew, Greek or Japanese read by a Russian page gives less (knowledge/42).
/// Any letter gives `ANY` or more in a wrong page as well.
const LONG: usize = 100;
const ANY: i64 = 25;
const LIKELY: i64 = 30;
const SURE: i64 = 42;
/// How often each letter from а to я is met in Russian, in thousandths.
const OFTEN: [i32; 32] = [80, 16, 45, 17, 30, 85, 9, 17, 74, 12, 35, 44, 32, 67, 110, 28, 47, 55, 63, 26, 3, 10, 5, 14, 7, 4, 1, 19, 17, 3, 6, 20];

impl Charset {
    pub fn name(self) -> &'static str {
        match self {
            Charset::Utf8 => "UTF-8", Charset::Utf16Le => "UTF-16 LE", Charset::Utf16Be => "UTF-16 BE",
            Charset::Windows1251 => "Windows-1251", Charset::Koi8R => "KOI8-R", Charset::Cp866 => "CP866", Charset::Windows1252 => "Windows-1252",
        }
    }
    pub fn named(name: &str) -> Option<Self> { ALL.into_iter().find(|charset| charset.name() == name) }
    /// The encoding a document names itself by, in the names in use.
    pub fn declared(name: &str) -> Option<Self> {
        let name: String = name.chars().filter(|ch| ch.is_ascii_alphanumeric()).map(|ch| ch.to_ascii_lowercase()).collect();
        Some(match name.as_str() {
            "utf8" => Charset::Utf8, "utf16" | "utf16le" => Charset::Utf16Le, "utf16be" => Charset::Utf16Be,
            "windows1251" | "win1251" | "cp1251" | "1251" => Charset::Windows1251, "koi8r" | "koi8" => Charset::Koi8R, "cp866" | "ibm866" | "dos866" | "866" => Charset::Cp866,
            // Browsers read all of these by the one page.
            "windows1252" | "win1252" | "cp1252" | "xcp1252" | "1252" | "iso88591" | "latin1" | "l1" | "usascii" | "ascii" => Charset::Windows1252,
            _ => return None,
        })
    }

    /// The bytes a line's end is looked for in at a time.
    pub fn unit(self) -> usize { if matches!(self, Charset::Utf16Le | Charset::Utf16Be) { 2 } else { 1 } }

    fn page(self) -> Option<[char; 128]> {
        let text = match self { Charset::Windows1251 => WINDOWS_1251, Charset::Koi8R => KOI8_R, Charset::Cp866 => CP_866, Charset::Windows1252 => WINDOWS_1252, _ => return None };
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

    /// The character of one byte from 0x80 on, in an encoding where each has its own.
    pub fn letter(self, byte: u8) -> Option<char> {
        let text = match self { Charset::Windows1251 => WINDOWS_1251, Charset::Koi8R => KOI8_R, Charset::Cp866 => CP_866, Charset::Windows1252 => WINDOWS_1252, _ => return None };
        text.chars().nth((byte as usize).checked_sub(0x80)?).filter(|&ch| ch != LOST)
    }

    /// The mark that a text in this encoding may begin with.
    pub fn mark(self) -> &'static [u8] {
        match self { Charset::Utf8 => &[0xEF, 0xBB, 0xBF], Charset::Utf16Le => &[0xFF, 0xFE], Charset::Utf16Be => &[0xFE, 0xFF], _ => &[] }
    }

    // The same with a character for each byte, so that all of them can be written back: those that a page leaves out are control
    // signs, as browsers have them.
    fn full(self) -> Option<[char; 128]> {
        let mut page = self.page()?;
        for (index, ch) in page.iter_mut().enumerate() { if *ch == LOST { *ch = (0x80 + index as u8) as char; } }
        Some(page)
    }

    /// The characters of `bytes` one after another, each with how many bytes it took; none for bytes that stand for nothing.
    pub fn letters(self, bytes: &[u8]) -> impl Iterator<Item = (Option<char>, usize)> + '_ {
        let (page, mut at) = (self.full(), 0);
        core::iter::from_fn(move || {
            let rest = bytes.get(at..).filter(|rest| !rest.is_empty())?;
            let unit = |index: usize| rest.get(2 * index..2 * index + 2).map(|two| { let two = [two[0], two[1]]; if self == Charset::Utf16Be { u16::from_be_bytes(two) } else { u16::from_le_bytes(two) } });
            let (ch, len) = match (&page, self) {
                (Some(page), _) => (if rest[0] < 0x80 { Some(rest[0] as char) } else { Some(page[rest[0] as usize - 0x80]) }, 1),
                (None, Charset::Utf8) => {
                    let start = &rest[..rest.len().min(4)];
                    let good = match core::str::from_utf8(start) { Ok(text) => text, Err(error) => core::str::from_utf8(&start[..error.valid_up_to()]).unwrap_or("") };
                    good.chars().next().map_or((None, 1), |ch| (Some(ch), ch.len_utf8()))
                }
                _ => match (unit(0), unit(1)) {
                    (Some(high @ 0xD800..=0xDBFF), Some(low @ 0xDC00..=0xDFFF)) => (char::from_u32(0x10000 + ((high as u32 & 0x3FF) << 10) + (low as u32 & 0x3FF)), 4),
                    (Some(one), _) => (char::from_u32(one as u32), 2),
                    (None, _) => (None, 1),
                },
            };
            at += len;
            Some((ch, len))
        })
    }

    /// The text of `bytes`, if all of them stand for something, so that the text gives the same ones back; none too without
    /// memory for it.
    pub fn whole(self, bytes: &[u8]) -> Option<String> {
        let mut len = 0;
        for (ch, _) in self.letters(bytes) { len += ch?.len_utf8(); }
        let mut text = String::new();
        text.try_reserve_exact(len).ok()?;
        text.extend(self.letters(bytes).filter_map(|(ch, _)| ch));
        Some(text)
    }

    pub fn coder(self) -> Coder {
        let mut page = [(LOST, 0); 128];
        if let Some(chars) = self.full() { for (index, (to, ch)) in page.iter_mut().zip(chars).enumerate() { *to = (ch, 0x80 + index as u8); } }
        page.sort_unstable();
        Coder { charset: self, page }
    }
}

/// Writes characters in an encoding.
pub struct Coder { charset: Charset, page: [(char, u8); 128] }

impl Coder {
    /// The bytes of `ch` and how many they are; none if the encoding does not have it.
    pub fn bytes(&self, ch: char) -> Option<([u8; 4], usize)> {
        let mut out = [0; 4];
        let len = match self.charset {
            Charset::Utf8 => ch.encode_utf8(&mut out).len(),
            Charset::Utf16Le | Charset::Utf16Be => {
                let mut units = [0; 2];
                let count = ch.encode_utf16(&mut units).len();
                for (to, unit) in out.chunks_exact_mut(2).zip(&units[..count]) { to.copy_from_slice(&if self.charset == Charset::Utf16Le { unit.to_le_bytes() } else { unit.to_be_bytes() }); }
                2 * count
            }
            _ if ch.is_ascii() => { out[0] = ch as u8; 1 }
            _ => { out[0] = self.page[self.page.binary_search_by_key(&ch, |&(own, _)| own).ok()?].1; 1 }
        };
        Some((out, len))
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
    PAGES.into_iter().max_by_key(|page| (page.page().map_or(i64::MIN, |chars| { let (score, counted) = likeness(looked, &chars); score - counted as i64 * ANY }), core::cmp::Reverse(*page as u8))).unwrap_or(Charset::Utf8)
}

/// The encoding of a file's bytes, the length of its mark and the text after that, if it is a text in another one than UTF-8:
/// one with a mark, or one without that reads as words and signs. Each byte stands for something in it.
pub fn other(bytes: &[u8]) -> Option<(Charset, usize, String)> {
    match mark(bytes) {
        Some((Charset::Utf8, _)) => return None,
        Some((charset, skipped)) => return charset.whole(&bytes[skipped..]).filter(|text| !text.contains('\0')).map(|text| (charset, skipped, text)),
        None => {}
    }
    let paired = bytes[..bytes.len().min(4096)].contains(&0);
    if !paired && core::str::from_utf8(bytes).is_ok() { return None; }
    let charset = guess(bytes);
    if charset == Charset::Utf8 || paired != (charset.unit() == 2) { return None; }
    // UTF-8 with some damage is not another encoding.
    if !paired && { let (whole, broken) = sequences(bytes); whole > broken } { return None; }
    // Of a table or a program some byte is a sign that no text has.
    let sign = |ch: char| ch < ' ' && !matches!(ch, '\t' | '\n' | '\x0B' | '\x0C' | '\r' | '\x1A' | '\x1B') || ch == '\x7F';
    let text = charset.whole(bytes).filter(|text| !text.contains(sign))?;
    let sure = if paired {
        // Numbers of two bytes give characters of every script.
        let (known, all) = text.chars().fold((0, 0), |(known, all), ch| (known + (ch < '\u{530}' || ('\u{2000}'..'\u{2200}').contains(&ch)) as usize, all + 1));
        all >= 8 && known * 8 >= all * 7 && text.contains([' ', '\n'])
    } else {
        // Western letters read by a Russian page stand among Latin ones, and Chinese ones give capitals inside of words.
        let (mut own, mut mixed, mut longer) = (0, 0, false);
        for word in text.split(|ch: char| !ch.is_alphabetic()).filter(|word| !word.is_ascii()) {
            let inside = word.chars().zip(word.chars().skip(1)).any(|(one, next)| one.is_lowercase() && next.is_uppercase());
            if !inside && word.chars().all(|ch| ('\u{400}'..'\u{500}').contains(&ch)) { own += 1; longer |= word.chars().nth(1).is_some(); } else { mixed += 1; }
        }
        let first = bytes.iter().position(|&byte| byte >= 0x80)?;
        let (score, counted) = likeness(&bytes[first..bytes.len().min(first + LOOKED)], &charset.page()?);
        longer && own > 4 * mixed && score > counted as i64 * if counted < LONG { LIKELY } else { SURE }
    };
    sure.then_some((charset, 0, text))
}

// UTF-8, or UTF-8 with a little damage: a code page gives next to no whole sequences.
fn is_utf8(bytes: &[u8]) -> bool { let (whole, broken) = sequences(bytes); broken == 0 || whole > broken * 10 }
// How many characters of several bytes there are, and how many places where the bytes are none.
fn sequences(mut bytes: &[u8]) -> (usize, usize) {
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
        let Some(next) = next else { return (whole, broken) };
        broken += 1;
        bytes = next;
    }
}

// How much `bytes` read by `page` look like Russian: its common letters, capitals only where a word begins. And how many
// characters that says: those of ASCII say nothing, nor do the lines of a table.
fn likeness(bytes: &[u8], page: &[char; 128]) -> (i64, usize) {
    let (mut score, mut counted, mut in_word) = (0i64, 0, false);
    let read = |byte: u8| if byte < 0x80 { byte as char } else { page[byte as usize - 0x80] };
    for (at, &byte) in bytes.iter().enumerate() {
        let ch = read(byte);
        // A line drawn goes on, or has a blank beside it, and no letter.
        let beside = [at.checked_sub(1), Some(at + 1)].map(|at| at.and_then(|at| bytes.get(at)).map_or(b' ', |&other| other));
        let drawn = ('\u{2500}'..'\u{25A0}').contains(&ch) && !beside.iter().any(|&other| read(other).is_alphabetic()) && beside.iter().any(|&other| other <= b' ' || other == byte);
        if drawn || at >= 2 && bytes[at - 2..at] == [byte; 2] { in_word = false; continue; }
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
        counted += (byte >= 0x80) as usize;
        in_word = letter;
    }
    (score, counted)
}

/// A character of the font Symbol, which has letters of its own in the places of others (Unicode's table of it).
pub fn symbol(ch: char) -> char {
    const FROM_40: &str = "≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
    const FROM_A0: &str = "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…│─↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√·¬∧∨⇔⇐⇑⇒⇓◊⟨®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ ⟩∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";
    let code = match ch as u32 { code @ 0xF020..=0xF0FF => code - 0xF000, code @ 0x20..=0xFF => code, _ => return ch };
    match code {
        0x22 => '∀', 0x24 => '∃', 0x27 => '∋', 0x2D => '−', 0x20..=0x3F => code as u8 as char,
        0x40..=0x7E => FROM_40.chars().nth(code as usize - 0x40).unwrap_or(' '),
        0xA0..=0xFE => FROM_A0.chars().nth(code as usize - 0xA0).unwrap_or(' '),
        _ => ' ',
    }
}
