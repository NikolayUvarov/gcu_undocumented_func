#![forbid(unsafe_code)]
//! Safe `#![no_std]` Unicode character properties, UTF-8/16/32 conversion, NFC/NFD/NFKC/NFKD
//! normalization, UAX #9 Bidirectional Algorithm, UAX #14/#29 break iteration, and charset
//! conversion core for `ports/icu/` (`650-DEV-0012`).

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

// General categories (`UCharCategory` in `unicode/uchar.h`)
pub const U_UNASSIGNED: u8 = 0;
pub const U_UPPERCASE_LETTER: u8 = 1;
pub const U_LOWERCASE_LETTER: u8 = 2;
pub const U_TITLECASE_LETTER: u8 = 3;
pub const U_MODIFIER_LETTER: u8 = 4;
pub const U_OTHER_LETTER: u8 = 5;
pub const U_NON_SPACING_MARK: u8 = 6;
pub const U_ENCLOSING_MARK: u8 = 7;
pub const U_COMBINING_SPACING_MARK: u8 = 8;
pub const U_DECIMAL_DIGIT_NUMBER: u8 = 9;
pub const U_LETTER_NUMBER: u8 = 10;
pub const U_OTHER_NUMBER: u8 = 11;
pub const U_SPACE_SEPARATOR: u8 = 12;
pub const U_LINE_SEPARATOR: u8 = 13;
pub const U_PARAGRAPH_SEPARATOR: u8 = 14;
pub const U_CONTROL_CHAR: u8 = 15;
pub const U_FORMAT_CHAR: u8 = 16;
pub const U_PRIVATE_USE_CHAR: u8 = 17;
pub const U_SURROGATE: u8 = 18;
pub const U_DASH_PUNCTUATION: u8 = 19;
pub const U_START_PUNCTUATION: u8 = 20;
pub const U_END_PUNCTUATION: u8 = 21;
pub const U_CONNECTOR_PUNCTUATION: u8 = 22;
pub const U_OTHER_PUNCTUATION: u8 = 23;
pub const U_MATH_SYMBOL: u8 = 24;
pub const U_CURRENCY_SYMBOL: u8 = 25;
pub const U_MODIFIER_SYMBOL: u8 = 26;
pub const U_OTHER_SYMBOL: u8 = 27;
pub const U_INITIAL_PUNCTUATION: u8 = 28;
pub const U_FINAL_PUNCTUATION: u8 = 29;

// Bidirectional character classes (`UCharDirection` in `unicode/uchar.h`)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum BidiClass {
    L = 0,
    R = 1,
    EN = 2,
    ES = 3,
    ET = 4,
    AN = 5,
    CS = 6,
    B = 7,
    S = 8,
    WS = 9,
    ON = 10,
    LRE = 11,
    LRO = 12,
    AL = 13,
    RLE = 14,
    RLO = 15,
    PDF = 16,
    NSM = 17,
    BN = 18,
    FSI = 19,
    LRI = 20,
    RLI = 21,
    PDI = 22,
}

// Script codes (`UScriptCode` in `unicode/uchar.h`)
pub const USCRIPT_INVALID_CODE: i32 = -1;
pub const USCRIPT_COMMON: i32 = 0;
pub const USCRIPT_INHERITED: i32 = 1;
pub const USCRIPT_ARABIC: i32 = 2;
pub const USCRIPT_ARMENIAN: i32 = 3;
pub const USCRIPT_BENGALI: i32 = 4;
pub const USCRIPT_CYRILLIC: i32 = 8;
pub const USCRIPT_DEVANAGARI: i32 = 10;
pub const USCRIPT_GEORGIAN: i32 = 12;
pub const USCRIPT_GREEK: i32 = 14;
pub const USCRIPT_HAN: i32 = 17;
pub const USCRIPT_HANGUL: i32 = 18;
pub const USCRIPT_HEBREW: i32 = 19;
pub const USCRIPT_HIRAGANA: i32 = 20;
pub const USCRIPT_KATAKANA: i32 = 22;
pub const USCRIPT_LATIN: i32 = 25;
pub const USCRIPT_THAI: i32 = 38;

// East Asian Width (`UEastAsianWidth`)
pub const U_EA_NEUTRAL: i32 = 0;
pub const U_EA_AMBIGUOUS: i32 = 1;
pub const U_EA_HALFWIDTH: i32 = 2;
pub const U_EA_FULLWIDTH: i32 = 3;
pub const U_EA_NARROW: i32 = 4;
pub const U_EA_WIDE: i32 = 5;

pub fn is_non_spacing_mark(c: u32) -> bool {
    matches!(
        c,
        0x0300..=0x036F
            | 0x0483..=0x0487
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0901..=0x0902
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x0E31
            | 0x0E34..=0x0E3A
            | 0x0E47..=0x0E4E
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20DC
            | 0x20E1
            | 0x20E5..=0x20F0
            | 0x3099..=0x309A
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xE0100..=0xE01EF
    )
}

pub fn is_combining_spacing_mark(c: u32) -> bool {
    matches!(
        c,
        0x0903 | 0x093B | 0x093E..=0x0940 | 0x0949..=0x094C | 0x094E..=0x094F
    )
}

pub fn is_enclosing_mark(c: u32) -> bool {
    matches!(c, 0x0488..=0x0489 | 0x20DD..=0x20E0 | 0x20E2..=0x20E4)
}

pub fn decimal_digit_value(c: u32) -> Option<u8> {
    let base = match c {
        0x0030..=0x0039 => 0x0030,
        0x0660..=0x0669 => 0x0660,
        0x06F0..=0x06F9 => 0x06F0,
        0x0966..=0x096F => 0x0966,
        0x0E50..=0x0E59 => 0x0E50,
        0xFF10..=0xFF19 => 0xFF10,
        _ => return None,
    };
    Some((c - base) as u8)
}

pub fn char_type(c: u32) -> u8 {
    if c > 0x10FFFF {
        return U_UNASSIGNED;
    }
    if (0xD800..=0xDFFF).contains(&c) {
        return U_SURROGATE;
    }
    if matches!(c, 0xE000..=0xF8FF | 0xF0000..=0xFFFFD | 0x100000..=0x10FFFD) {
        return U_PRIVATE_USE_CHAR;
    }
    if matches!(c, 0xFDD0..=0xFDEF) || (c & 0xFFFE) == 0xFFFE {
        return U_UNASSIGNED;
    }
    if matches!(c, 0x0000..=0x001F | 0x007F..=0x009F) {
        return U_CONTROL_CHAR;
    }
    if c == 0x2028 {
        return U_LINE_SEPARATOR;
    }
    if c == 0x2029 {
        return U_PARAGRAPH_SEPARATOR;
    }
    if matches!(
        c,
        0x00AD
            | 0x061C
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
    ) {
        return U_FORMAT_CHAR;
    }
    if is_non_spacing_mark(c) {
        return U_NON_SPACING_MARK;
    }
    if is_combining_spacing_mark(c) {
        return U_COMBINING_SPACING_MARK;
    }
    if is_enclosing_mark(c) {
        return U_ENCLOSING_MARK;
    }
    if decimal_digit_value(c).is_some() {
        return U_DECIMAL_DIGIT_NUMBER;
    }
    if matches!(c, 0x2160..=0x2182) {
        return U_LETTER_NUMBER;
    }
    if matches!(c, 0x00B2..=0x00B3 | 0x00B9 | 0x00BC..=0x00BE | 0x2070 | 0x2074..=0x2079) {
        return U_OTHER_NUMBER;
    }
    if matches!(c, 0x0020 | 0x00A0 | 0x1680 | 0x2000..=0x200A | 0x202F | 0x205F | 0x3000) {
        return U_SPACE_SEPARATOR;
    }
    // Titlecase letters (Dz, Lj, Nj, Greek titlecase)
    if matches!(c, 0x01C5 | 0x01C8 | 0x01CB | 0x01F2 | 0x1F88..=0x1F8F | 0x1F98..=0x1F9F | 0x1FA8..=0x1FAF) {
        return U_TITLECASE_LETTER;
    }
    if matches!(c, 0x02B0..=0x02C1 | 0x02C6..=0x02D1 | 0x02E0..=0x02E4 | 0x3005 | 0x30FC) {
        return U_MODIFIER_LETTER;
    }
    if let Some(ch) = char::from_u32(c) {
        if ch.is_uppercase() {
            return U_UPPERCASE_LETTER;
        }
        if ch.is_lowercase() {
            return U_LOWERCASE_LETTER;
        }
        if ch.is_alphabetic() {
            return U_OTHER_LETTER;
        }
    }
    match c {
        0x002D | 0x058A | 0x2010..=0x2015 | 0xFE58 | 0xFE63 | 0xFF0D => U_DASH_PUNCTUATION,
        0x0028 | 0x005B | 0x007B | 0x27E8 | 0x3008 | 0x300A | 0x300C | 0x300E | 0x3010
        | 0xFF08 | 0xFF3B | 0xFF5B => U_START_PUNCTUATION,
        0x0029 | 0x005D | 0x007D | 0x27E9 | 0x3009 | 0x300B | 0x300D | 0x300F | 0x3011
        | 0xFF09 | 0xFF3D | 0xFF5D => U_END_PUNCTUATION,
        0x005F | 0x203F..=0x2040 | 0x2054 | 0xFE33..=0xFE34 | 0xFE4D..=0xFE4F | 0xFF3F => {
            U_CONNECTOR_PUNCTUATION
        }
        0x00AB | 0x2018 | 0x201B..=0x201C | 0x201F | 0x2039 => U_INITIAL_PUNCTUATION,
        0x00BB | 0x2019 | 0x201D | 0x203A => U_FINAL_PUNCTUATION,
        0x0021..=0x0023
        | 0x0025..=0x0027
        | 0x002A
        | 0x002C
        | 0x002E..=0x002F
        | 0x003A..=0x003B
        | 0x003F..=0x0040
        | 0x005C
        | 0x00A1
        | 0x00A7
        | 0x00B6..=0x00B7
        | 0x00BF
        | 0x05BE
        | 0x05C0
        | 0x05C3
        | 0x060C..=0x060D
        | 0x061B
        | 0x061F
        | 0x2016..=0x2017
        | 0x2020..=0x2027
        | 0x2030..=0x2038
        | 0x3001..=0x3003
        | 0xFF01..=0xFF03
        | 0xFF05..=0xFF07
        | 0xFF0A
        | 0xFF0C
        | 0xFF0E..=0xFF0F
        | 0xFF1A..=0xFF1B
        | 0xFF1F..=0xFF20 => U_OTHER_PUNCTUATION,
        0x0024 | 0x00A2..=0x00A5 | 0x20A0..=0x20CF | 0xFF04 => U_CURRENCY_SYMBOL,
        0x002B | 0x003C..=0x003E | 0x007C | 0x007E | 0x00AC | 0x00B1 | 0x00D7 | 0x00F7
        | 0x2044 | 0x2190..=0x21FF | 0x2200..=0x22FF => U_MATH_SYMBOL,
        0x005E | 0x0060 | 0x00A8 | 0x00AF | 0x00B4 | 0x00B8 | 0x02C2..=0x02C5 | 0x02D2..=0x02DF => {
            U_MODIFIER_SYMBOL
        }
        0x00A6 | 0x00A9 | 0x00AE | 0x00B0 | 0x2100..=0x214F | 0x2300..=0x27BF | 0x1F300..=0x1FAFF => {
            U_OTHER_SYMBOL
        }
        _ => U_UNASSIGNED,
    }
}

pub fn script_of(c: u32) -> i32 {
    if c > 0x10FFFF {
        return USCRIPT_INVALID_CODE;
    }
    if is_non_spacing_mark(c) && matches!(c, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20F0 | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F) {
        return USCRIPT_INHERITED;
    }
    match c {
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00AA
        | 0x00BA
        | 0x00C0..=0x00D6
        | 0x00D8..=0x00F6
        | 0x00F8..=0x02B8
        | 0x1E00..=0x1EFF
        | 0x212A..=0x212B
        | 0xFB00..=0xFB06
        | 0xFF21..=0xFF3A
        | 0xFF41..=0xFF5A => USCRIPT_LATIN,
        0x0370..=0x03FF | 0x1F00..=0x1FFF | 0x2126 => USCRIPT_GREEK,
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => USCRIPT_CYRILLIC,
        0x0530..=0x058F => USCRIPT_ARMENIAN,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => USCRIPT_HEBREW,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            USCRIPT_ARABIC
        }
        0x0900..=0x097F => USCRIPT_DEVANAGARI,
        0x0980..=0x09FF => USCRIPT_BENGALI,
        0x0E00..=0x0E7F => USCRIPT_THAI,
        0x10A0..=0x10FF => USCRIPT_GEORGIAN,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF => USCRIPT_HANGUL,
        0x3040..=0x309F => USCRIPT_HIRAGANA,
        0x30A0..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D => USCRIPT_KATAKANA,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2CEAF => USCRIPT_HAN,
        _ => USCRIPT_COMMON,
    }
}

pub fn east_asian_width(c: u32) -> i32 {
    match c {
        0x3000 | 0xFF01..=0xFF60 | 0xFFE0..=0xFFE6 => U_EA_FULLWIDTH,
        0x20A9 | 0xFF61..=0xFFDC | 0xFFE8..=0xFFEE => U_EA_HALFWIDTH,
        0x1100..=0x115F
        | 0x2E80..=0x303E
        | 0x3041..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x2FFFD => U_EA_WIDE,
        0x0020..=0x007E | 0x00A2..=0x00A3 | 0x00A5..=0x00A6 | 0x00AC | 0x00AF => U_EA_NARROW,
        0x00A1 | 0x00A4 | 0x00A7..=0x00A8 | 0x00AA | 0x00AD..=0x00AE | 0x00B0..=0x00B4
        | 0x00B6..=0x00BA | 0x00BC..=0x00BF | 0x00D7 | 0x00F7 | 0x0391..=0x03C9
        | 0x0410..=0x044F => U_EA_AMBIGUOUS,
        _ => U_EA_NEUTRAL,
    }
}

pub fn char_direction(c: u32) -> BidiClass {
    match c {
        0x202A => return BidiClass::LRE,
        0x202B => return BidiClass::RLE,
        0x202C => return BidiClass::PDF,
        0x202D => return BidiClass::LRO,
        0x202E => return BidiClass::RLO,
        0x2066 => return BidiClass::LRI,
        0x2067 => return BidiClass::RLI,
        0x2068 => return BidiClass::FSI,
        0x2069 => return BidiClass::PDI,
        0x200E => return BidiClass::L,
        0x200F => return BidiClass::R,
        0x061C => return BidiClass::AL,
        0x000A | 0x000D | 0x001C..=0x001E | 0x0085 | 0x2029 => return BidiClass::B,
        0x0009 | 0x000B | 0x001F => return BidiClass::S,
        0x000C | 0x0020 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x205F | 0x3000 => {
            return BidiClass::WS;
        }
        0x0000..=0x0008
        | 0x000E..=0x001B
        | 0x007F..=0x0084
        | 0x0086..=0x009F
        | 0x00AD
        | 0x200B..=0x200D
        | 0x2060..=0x2064
        | 0xFEFF => return BidiClass::BN,
        _ => {}
    }

    if is_non_spacing_mark(c) || is_enclosing_mark(c) {
        return BidiClass::NSM;
    }

    // Arabic numbers
    if matches!(c, 0x0660..=0x0669 | 0x066B..=0x066C) {
        return BidiClass::AN;
    }
    // European numbers (including Extended Arabic-Indic U+06F0..06F9 per UAX #9)
    if matches!(c, 0x0030..=0x0039 | 0x00B2..=0x00B3 | 0x00B9 | 0x06F0..=0x06F9 | 0xFF10..=0xFF19) {
        return BidiClass::EN;
    }
    if matches!(c, 0x002B | 0x002D | 0x2212) {
        return BidiClass::ES;
    }
    if matches!(
        c,
        0x0023..=0x0025 | 0x00A2..=0x00A5 | 0x00B0..=0x00B1 | 0x2030..=0x2034 | 0x20A0..=0x20CF
    ) {
        return BidiClass::ET;
    }
    if matches!(c, 0x002C | 0x002E..=0x002F | 0x003A | 0x00A0 | 0x060C | 0x202F | 0x2044) {
        return BidiClass::CS;
    }

    // Right-to-Left (Hebrew, Thaana, etc.)
    if matches!(c, 0x0590..=0x05FF | 0x07C0..=0x085F | 0xFB1D..=0xFB4F | 0x10800..=0x10BFF) {
        return BidiClass::R;
    }
    // Right-to-Left Arabic (Arabic, Syriac, Arabic Presentation Forms)
    if matches!(
        c,
        0x0600..=0x06FF | 0x0700..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE
    ) {
        return BidiClass::AL;
    }

    let ct = char_type(c);
    if matches!(
        ct,
        U_UPPERCASE_LETTER
            | U_LOWERCASE_LETTER
            | U_TITLECASE_LETTER
            | U_MODIFIER_LETTER
            | U_OTHER_LETTER
            | U_COMBINING_SPACING_MARK
            | U_LETTER_NUMBER
    ) {
        return BidiClass::L;
    }
    BidiClass::ON
}

pub fn combining_class(c: u32) -> u8 {
    match c {
        0x0334..=0x0338 => 1,
        0x093C | 0x09BC | 0x0A3C | 0x0ABC | 0x0B3C => 7,
        0x3099..=0x309A => 8,
        0x094D | 0x09CD | 0x0A4D | 0x0ACD | 0x0B4D | 0x0BCD | 0x0C4D | 0x0CCD | 0x0D4D => 9,
        0x05B0..=0x05B9 => (c - 0x05B0 + 10) as u8,
        0x05BB..=0x05BD => (c - 0x05BB + 20) as u8,
        0x05BF => 23,
        0x05C1 => 24,
        0x05C2 => 25,
        0x05C7 => 18,
        0x064B..=0x0652 => (c - 0x064B + 27) as u8,
        0x0653 => 230,
        0x0654 => 230,
        0x0655 => 220,
        0x0670 => 35,
        0x0321..=0x0322 | 0x0327..=0x0328 => 202,
        0x031B => 216,
        0x0316..=0x0319
        | 0x031C..=0x0320
        | 0x0323..=0x0326
        | 0x0329..=0x0333
        | 0x0339..=0x033C
        | 0x0347..=0x0349
        | 0x034D..=0x034E
        | 0x0353..=0x0356 => 220,
        0x0300..=0x0314
        | 0x033D..=0x0344
        | 0x0346
        | 0x034A..=0x034C
        | 0x0350..=0x0352
        | 0x0357
        | 0x0363..=0x036F
        | 0x0591..=0x05AF => 230,
        0x0315 | 0x031A | 0x0358 => 232,
        0x035C | 0x035F => 233,
        0x035D..=0x035E | 0x0360..=0x0361 => 234,
        0x0345 => 240,
        _ => 0,
    }
}

const MIRROR_PAIRS: &[(u32, u32)] = &[
    (0x0028, 0x0029), // ( )
    (0x003C, 0x003E), // < >
    (0x005B, 0x005D), // [ ]
    (0x007B, 0x007D), // { }
    (0x00AB, 0x00BB), // « »
    (0x2039, 0x203A), // ‹ ›
    (0x2045, 0x2046), // ⁅ ⁆
    (0x207D, 0x207E), // ⁽ ⁾
    (0x208D, 0x208E), // ₍ ₎
    (0x2264, 0x2265), // ≤ ≥
    (0x2308, 0x2309), // ⌈ ⌉
    (0x230A, 0x230B), // ⌊ ⌋
    (0x2329, 0x232A), // 〈 〉
    (0x27E6, 0x27E7), // ⟦ ⟧
    (0x27E8, 0x27E9), // ⟨ ⟩
    (0x27EA, 0x27EB), // ⟪ ⟫
    (0x3008, 0x3009), // 〈 〉
    (0x300A, 0x300B), // 《 》
    (0x300C, 0x300D), // 「 」
    (0x300E, 0x300F), // 『 』
    (0x3010, 0x3011), // 【 】
    (0xFF08, 0xFF09), // （ ）
    (0xFF1C, 0xFF1E), // ＜ ＞
    (0xFF3B, 0xFF3D), // ［ ］
    (0xFF5B, 0xFF5D), // ｛ ｝
];

pub fn char_mirror(c: u32) -> u32 {
    for &(a, b) in MIRROR_PAIRS {
        if c == a {
            return b;
        }
        if c == b {
            return a;
        }
    }
    c
}

pub fn tolower_char(c: u32) -> u32 {
    if let Some(ch) = char::from_u32(c) {
        let mut it = ch.to_lowercase();
        if let Some(first) = it.next() {
            if it.next().is_none() {
                return first as u32;
            }
        }
    }
    c
}

pub fn toupper_char(c: u32) -> u32 {
    if let Some(ch) = char::from_u32(c) {
        let mut it = ch.to_uppercase();
        if let Some(first) = it.next() {
            if it.next().is_none() {
                return first as u32;
            }
        }
    }
    c
}

pub fn totitle_char(c: u32) -> u32 {
    match c {
        0x01C4 | 0x01C5 | 0x01C6 => 0x01C5,
        0x01C7 | 0x01C8 | 0x01C9 => 0x01C8,
        0x01CA | 0x01CB | 0x01CC => 0x01CB,
        0x01F1 | 0x01F2 | 0x01F3 => 0x01F2,
        _ => toupper_char(c),
    }
}

pub fn fold_case_char(c: u32) -> u32 {
    match c {
        0x00B5 => 0x03BC, // µ -> μ
        0x017F => 0x0073, // ſ -> s
        0x03C2 => 0x03C3, // ς -> σ
        0x1E9E => 0x00DF, // ẞ -> ß (single-codepoint fold)
        _ => tolower_char(c),
    }
}

pub fn fold_case_expand(c: u32, out: &mut Vec<u32>) {
    match c {
        0x00DF | 0x1E9E => {
            out.push(b's' as u32);
            out.push(b's' as u32);
        }
        0xFB00 => {
            out.push(b'f' as u32);
            out.push(b'f' as u32);
        }
        0xFB01 => {
            out.push(b'f' as u32);
            out.push(b'i' as u32);
        }
        0xFB02 => {
            out.push(b'f' as u32);
            out.push(b'l' as u32);
        }
        0xFB03 => {
            out.push(b'f' as u32);
            out.push(b'f' as u32);
            out.push(b'i' as u32);
        }
        0xFB04 => {
            out.push(b'f' as u32);
            out.push(b'f' as u32);
            out.push(b'l' as u32);
        }
        _ => {
            if let Some(ch) = char::from_u32(c) {
                for lc in ch.to_lowercase() {
                    out.push(fold_case_char(lc as u32));
                }
            } else {
                out.push(c);
            }
        }
    }
}

// ============================================================================
// UTF-8 / UTF-16 / UTF-32 Codecs
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CodecError {
    InvalidChar,
    TruncatedChar,
}

pub fn utf8_to_utf16(bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b0 = bytes[i];
        let cp: u32;
        if b0 < 0x80 {
            cp = b0 as u32;
            i += 1;
        } else if (0xC2..=0xDF).contains(&b0) {
            if i + 1 >= bytes.len() {
                return Err(CodecError::TruncatedChar);
            }
            let b1 = bytes[i + 1];
            if (b1 & 0xC0) != 0x80 {
                return Err(CodecError::InvalidChar);
            }
            cp = (((b0 & 0x1F) as u32) << 6) | ((b1 & 0x3F) as u32);
            i += 2;
        } else if (0xE0..=0xEF).contains(&b0) {
            if i + 2 >= bytes.len() {
                return Err(CodecError::TruncatedChar);
            }
            let b1 = bytes[i + 1];
            let b2 = bytes[i + 2];
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 {
                return Err(CodecError::InvalidChar);
            }
            if (b0 == 0xE0 && b1 < 0xA0) || (b0 == 0xED && b1 >= 0xA0) {
                return Err(CodecError::InvalidChar);
            }
            cp = (((b0 & 0x0F) as u32) << 12) | (((b1 & 0x3F) as u32) << 6) | ((b2 & 0x3F) as u32);
            i += 3;
        } else if (0xF0..=0xF4).contains(&b0) {
            if i + 3 >= bytes.len() {
                return Err(CodecError::TruncatedChar);
            }
            let b1 = bytes[i + 1];
            let b2 = bytes[i + 2];
            let b3 = bytes[i + 3];
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 || (b3 & 0xC0) != 0x80 {
                return Err(CodecError::InvalidChar);
            }
            if (b0 == 0xF0 && b1 < 0x90) || (b0 == 0xF4 && b1 >= 0x90) {
                return Err(CodecError::InvalidChar);
            }
            cp = (((b0 & 0x07) as u32) << 18)
                | (((b1 & 0x3F) as u32) << 12)
                | (((b2 & 0x3F) as u32) << 6)
                | ((b3 & 0x3F) as u32);
            i += 4;
        } else {
            return Err(CodecError::InvalidChar);
        }
        push_utf16(&mut out, cp);
    }
    Ok(out)
}

pub fn utf16_to_utf8(units: &[u16]) -> Result<Vec<u8>, CodecError> {
    let cps = utf16_to_utf32(units)?;
    let mut out = Vec::with_capacity(cps.len() * 2);
    for cp in cps {
        if let Some(ch) = char::from_u32(cp) {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        } else {
            return Err(CodecError::InvalidChar);
        }
    }
    Ok(out)
}

pub fn utf16_to_utf32(units: &[u16]) -> Result<Vec<u32>, CodecError> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0usize;
    while i < units.len() {
        let u = units[i];
        if (0xD800..=0xDBFF).contains(&u) {
            if i + 1 >= units.len() {
                return Err(CodecError::TruncatedChar);
            }
            let t = units[i + 1];
            if !(0xDC00..=0xDFFF).contains(&t) {
                return Err(CodecError::InvalidChar);
            }
            let cp = 0x10000 + (((u - 0xD800) as u32) << 10) + ((t - 0xDC00) as u32);
            out.push(cp);
            i += 2;
        } else if (0xDC00..=0xDFFF).contains(&u) {
            return Err(CodecError::InvalidChar);
        } else {
            out.push(u as u32);
            i += 1;
        }
    }
    Ok(out)
}

pub fn utf32_to_utf16(cps: &[u32]) -> Result<Vec<u16>, CodecError> {
    let mut out = Vec::with_capacity(cps.len());
    for &cp in cps {
        if cp > 0x10FFFF || (0xD800..=0xDFFF).contains(&cp) {
            return Err(CodecError::InvalidChar);
        }
        push_utf16(&mut out, cp);
    }
    Ok(out)
}

#[inline]
pub fn push_utf16(out: &mut Vec<u16>, cp: u32) {
    if cp <= 0xFFFF {
        out.push(cp as u16);
    } else {
        let s = cp - 0x10000;
        out.push(0xD800 + ((s >> 10) as u16));
        out.push(0xDC00 + ((s & 0x3FF) as u16));
    }
}

// ============================================================================
// NFC / NFD / NFKC / NFKD Normalization (UAX #15)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NormForm {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
}

const HANGUL_SBASE: u32 = 0xAC00;
const HANGUL_LBASE: u32 = 0x1100;
const HANGUL_VBASE: u32 = 0x1161;
const HANGUL_TBASE: u32 = 0x11A7;
const HANGUL_LCOUNT: u32 = 19;
const HANGUL_VCOUNT: u32 = 21;
const HANGUL_TCOUNT: u32 = 28;
const HANGUL_NCOUNT: u32 = HANGUL_VCOUNT * HANGUL_TCOUNT; // 588
const HANGUL_SCOUNT: u32 = HANGUL_LCOUNT * HANGUL_NCOUNT; // 11172

// Canonical 2-way decompositions `(precomposed, lead, combining)`.
// Sorted by `precomposed` for binary search; recursive application expands multi-mark codepoints.
const CANONICAL_PAIRS: &[(u32, u32, u32)] = &[
    // Latin-1 Supplement
    (0x00C0, 0x0041, 0x0300),
    (0x00C1, 0x0041, 0x0301),
    (0x00C2, 0x0041, 0x0302),
    (0x00C3, 0x0041, 0x0303),
    (0x00C4, 0x0041, 0x0308),
    (0x00C5, 0x0041, 0x030A),
    (0x00C7, 0x0043, 0x0327),
    (0x00C8, 0x0045, 0x0300),
    (0x00C9, 0x0045, 0x0301),
    (0x00CA, 0x0045, 0x0302),
    (0x00CB, 0x0045, 0x0308),
    (0x00CC, 0x0049, 0x0300),
    (0x00CD, 0x0049, 0x0301),
    (0x00CE, 0x0049, 0x0302),
    (0x00CF, 0x0049, 0x0308),
    (0x00D1, 0x004E, 0x0303),
    (0x00D2, 0x004F, 0x0300),
    (0x00D3, 0x004F, 0x0301),
    (0x00D4, 0x004F, 0x0302),
    (0x00D5, 0x004F, 0x0303),
    (0x00D6, 0x004F, 0x0308),
    (0x00D9, 0x0055, 0x0300),
    (0x00DA, 0x0055, 0x0301),
    (0x00DB, 0x0055, 0x0302),
    (0x00DC, 0x0055, 0x0308),
    (0x00DD, 0x0059, 0x0301),
    (0x00E0, 0x0061, 0x0300),
    (0x00E1, 0x0061, 0x0301),
    (0x00E2, 0x0061, 0x0302),
    (0x00E3, 0x0061, 0x0303),
    (0x00E4, 0x0061, 0x0308),
    (0x00E5, 0x0061, 0x030A),
    (0x00E7, 0x0063, 0x0327),
    (0x00E8, 0x0065, 0x0300),
    (0x00E9, 0x0065, 0x0301),
    (0x00EA, 0x0065, 0x0302),
    (0x00EB, 0x0065, 0x0308),
    (0x00EC, 0x0069, 0x0300),
    (0x00ED, 0x0069, 0x0301),
    (0x00EE, 0x0069, 0x0302),
    (0x00EF, 0x0069, 0x0308),
    (0x00F1, 0x006E, 0x0303),
    (0x00F2, 0x006F, 0x0300),
    (0x00F3, 0x006F, 0x0301),
    (0x00F4, 0x006F, 0x0302),
    (0x00F5, 0x006F, 0x0303),
    (0x00F6, 0x006F, 0x0308),
    (0x00F9, 0x0075, 0x0300),
    (0x00FA, 0x0075, 0x0301),
    (0x00FB, 0x0075, 0x0302),
    (0x00FC, 0x0075, 0x0308),
    (0x00FD, 0x0079, 0x0301),
    (0x00FF, 0x0079, 0x0308),
    // Latin Extended-A
    (0x0100, 0x0041, 0x0304),
    (0x0101, 0x0061, 0x0304),
    (0x0102, 0x0041, 0x0306),
    (0x0103, 0x0061, 0x0306),
    (0x0104, 0x0041, 0x0328),
    (0x0105, 0x0061, 0x0328),
    (0x0106, 0x0043, 0x0301),
    (0x0107, 0x0063, 0x0301),
    (0x010C, 0x0043, 0x030C),
    (0x010D, 0x0063, 0x030C),
    (0x010E, 0x0044, 0x030C),
    (0x010F, 0x0064, 0x030C),
    (0x0112, 0x0045, 0x0304),
    (0x0113, 0x0065, 0x0304),
    (0x0118, 0x0045, 0x0328),
    (0x0119, 0x0065, 0x0328),
    (0x011A, 0x0045, 0x030C),
    (0x011B, 0x0065, 0x030C),
    (0x011E, 0x0047, 0x0306),
    (0x011F, 0x0067, 0x0306),
    (0x012A, 0x0049, 0x0304),
    (0x012B, 0x0069, 0x0304),
    (0x0130, 0x0049, 0x0307),
    (0x0143, 0x004E, 0x0301),
    (0x0144, 0x006E, 0x0301),
    (0x0147, 0x004E, 0x030C),
    (0x0148, 0x006E, 0x030C),
    (0x014C, 0x004F, 0x0304),
    (0x014D, 0x006F, 0x0304),
    (0x0158, 0x0052, 0x030C),
    (0x0159, 0x0072, 0x030C),
    (0x015A, 0x0053, 0x0301),
    (0x015B, 0x0073, 0x0301),
    (0x015E, 0x0053, 0x0327),
    (0x015F, 0x0073, 0x0327),
    (0x0160, 0x0053, 0x030C),
    (0x0161, 0x0073, 0x030C),
    (0x0164, 0x0054, 0x030C),
    (0x0165, 0x0074, 0x030C),
    (0x016A, 0x0055, 0x0304),
    (0x016B, 0x0075, 0x0304),
    (0x016E, 0x0055, 0x030A),
    (0x016F, 0x0075, 0x030A),
    (0x0179, 0x005A, 0x0301),
    (0x017A, 0x007A, 0x0301),
    (0x017B, 0x005A, 0x0307),
    (0x017C, 0x007A, 0x0307),
    (0x017D, 0x005A, 0x030C),
    (0x017E, 0x007A, 0x030C),
    (0x01A0, 0x004F, 0x031B),
    (0x01A1, 0x006F, 0x031B),
    (0x01AF, 0x0055, 0x031B),
    (0x01B0, 0x0075, 0x031B),
    // Greek & Cyrillic
    (0x0386, 0x0391, 0x0301),
    (0x0388, 0x0395, 0x0301),
    (0x0389, 0x0397, 0x0301),
    (0x038A, 0x0399, 0x0301),
    (0x038C, 0x039F, 0x0301),
    (0x038E, 0x03A5, 0x0301),
    (0x038F, 0x03A9, 0x0301),
    (0x0390, 0x03CA, 0x0301),
    (0x03AA, 0x0399, 0x0308),
    (0x03AB, 0x03A5, 0x0308),
    (0x03AC, 0x03B1, 0x0301),
    (0x03AD, 0x03B5, 0x0301),
    (0x03AE, 0x03B7, 0x0301),
    (0x03AF, 0x03B9, 0x0301),
    (0x03B0, 0x03CB, 0x0301),
    (0x03CA, 0x03B9, 0x0308),
    (0x03CB, 0x03C5, 0x0308),
    (0x03CC, 0x03BF, 0x0301),
    (0x03CD, 0x03C5, 0x0301),
    (0x03CE, 0x03C9, 0x0301),
    (0x0400, 0x0415, 0x0300),
    (0x0401, 0x0415, 0x0308),
    (0x0403, 0x0413, 0x0301),
    (0x0407, 0x0406, 0x0308),
    (0x040C, 0x041A, 0x0301),
    (0x040D, 0x0418, 0x0300),
    (0x040E, 0x0423, 0x0306),
    (0x0419, 0x0418, 0x0306),
    (0x0439, 0x0438, 0x0306),
    (0x0450, 0x0435, 0x0300),
    (0x0451, 0x0435, 0x0308),
    (0x0453, 0x0433, 0x0301),
    (0x0457, 0x0456, 0x0308),
    (0x045C, 0x043A, 0x0301),
    (0x045D, 0x0438, 0x0300),
    (0x045E, 0x0443, 0x0306),
    // Latin Extended Additional (Vietnamese / multi-diacritic)
    (0x1EA0, 0x0041, 0x0323),
    (0x1EA1, 0x0061, 0x0323),
    (0x1EA4, 0x00C2, 0x0301),
    (0x1EA5, 0x00E2, 0x0301),
    (0x1EA6, 0x00C2, 0x0300),
    (0x1EA7, 0x00E2, 0x0300),
    (0x1EAC, 0x1EA0, 0x0302),
    (0x1EAD, 0x1EA1, 0x0302),
    (0x1EBF, 0x00EA, 0x0301),
    (0x1ED1, 0x00F4, 0x0301),
    // Kana voiced / semi-voiced
    (0x304C, 0x304B, 0x3099),
    (0x304E, 0x304D, 0x3099),
    (0x3050, 0x304F, 0x3099),
    (0x3052, 0x3051, 0x3099),
    (0x3054, 0x3053, 0x3099),
    (0x3070, 0x306F, 0x3099),
    (0x3071, 0x306F, 0x309A),
    (0x30AC, 0x30AB, 0x3099),
    (0x30AE, 0x30AD, 0x3099),
    (0x30D0, 0x30CF, 0x3099),
    (0x30D1, 0x30CF, 0x309A),
];

fn lookup_canonical_pair(cp: u32) -> Option<(u32, u32)> {
    let idx = CANONICAL_PAIRS.binary_search_by_key(&cp, |&(pre, _, _)| pre).ok()?;
    let (_, a, b) = CANONICAL_PAIRS[idx];
    Some((a, b))
}

fn singleton_canonical(cp: u32) -> Option<u32> {
    match cp {
        0x0340 => Some(0x0300),
        0x0341 => Some(0x0301),
        0x0344 => None, // handled separately below (0308 + 0301)
        0x1FEF => Some(0x0060),
        0x2126 => Some(0x03A9), // Ohm -> Omega
        0x212A => Some(0x004B), // Kelvin -> K
        0x212B => Some(0x00C5), // Angstrom -> Å
        _ => None,
    }
}

fn compat_decompose_one(cp: u32) -> Option<&'static [u32]> {
    match cp {
        0x00A0 | 0x3000 => Some(&[0x0020]),
        0x00AA => Some(&[0x0061]),
        0x00B2 => Some(&[0x0032]),
        0x00B3 => Some(&[0x0033]),
        0x00B5 => Some(&[0x03BC]),
        0x00B9 => Some(&[0x0031]),
        0x00BA => Some(&[0x006F]),
        0x00BC => Some(&[0x0031, 0x2044, 0x0034]),
        0x00BD => Some(&[0x0031, 0x2044, 0x0032]),
        0x00BE => Some(&[0x0033, 0x2044, 0x0034]),
        0x0132 => Some(&[0x0049, 0x004A]),
        0x0133 => Some(&[0x0069, 0x006A]),
        0x017F => Some(&[0x0073]),
        0x2070 => Some(&[0x0030]),
        0x2122 => Some(&[0x0054, 0x004D]),
        0x2160 => Some(&[0x0049]),
        0x2161 => Some(&[0x0049, 0x0049]),
        0x2162 => Some(&[0x0049, 0x0049, 0x0049]),
        0x2163 => Some(&[0x0049, 0x0056]),
        0x2164 => Some(&[0x0056]),
        0x2169 => Some(&[0x0058]),
        0xFB00 => Some(&[0x0066, 0x0066]),
        0xFB01 => Some(&[0x0066, 0x0069]),
        0xFB02 => Some(&[0x0066, 0x006C]),
        0xFB03 => Some(&[0x0066, 0x0066, 0x0069]),
        0xFB04 => Some(&[0x0066, 0x0066, 0x006C]),
        0xFB05 | 0xFB06 => Some(&[0x0073, 0x0074]),
        _ => None,
    }
}

fn decompose_recursive(cp: u32, compat: bool, out: &mut Vec<u32>) {
    // Hangul syllable S -> L + V (+ T)
    if (HANGUL_SBASE..HANGUL_SBASE + HANGUL_SCOUNT).contains(&cp) {
        let s_idx = cp - HANGUL_SBASE;
        let l = HANGUL_LBASE + s_idx / HANGUL_NCOUNT;
        let v = HANGUL_VBASE + (s_idx % HANGUL_NCOUNT) / HANGUL_TCOUNT;
        let t = s_idx % HANGUL_TCOUNT;
        out.push(l);
        out.push(v);
        if t != 0 {
            out.push(HANGUL_TBASE + t);
        }
        return;
    }
    if cp == 0x0344 {
        out.push(0x0308);
        out.push(0x0301);
        return;
    }
    if let Some(single) = singleton_canonical(cp) {
        decompose_recursive(single, compat, out);
        return;
    }
    if let Some((a, b)) = lookup_canonical_pair(cp) {
        decompose_recursive(a, compat, out);
        decompose_recursive(b, compat, out);
        return;
    }
    if compat {
        if (0xFF01..=0xFF5E).contains(&cp) {
            decompose_recursive(cp - 0xFEE0, true, out);
            return;
        }
        if let Some(seq) = compat_decompose_one(cp) {
            for &sub in seq {
                decompose_recursive(sub, true, out);
            }
            return;
        }
    }
    out.push(cp);
}

fn canonical_order(seq: &mut [u32]) {
    let mut i = 1usize;
    while i < seq.len() {
        let ccc_i = combining_class(seq[i]);
        if ccc_i != 0 {
            let mut j = i;
            while j > 0 {
                let ccc_prev = combining_class(seq[j - 1]);
                if ccc_prev == 0 || ccc_prev <= ccc_i {
                    break;
                }
                seq.swap(j - 1, j);
                j -= 1;
            }
        }
        i += 1;
    }
}

pub fn compose_pair(a: u32, b: u32) -> Option<u32> {
    // Hangul L + V -> LV
    if (HANGUL_LBASE..HANGUL_LBASE + HANGUL_LCOUNT).contains(&a)
        && (HANGUL_VBASE..HANGUL_VBASE + HANGUL_VCOUNT).contains(&b)
    {
        let l_idx = a - HANGUL_LBASE;
        let v_idx = b - HANGUL_VBASE;
        return Some(HANGUL_SBASE + (l_idx * HANGUL_VCOUNT + v_idx) * HANGUL_TCOUNT);
    }
    // Hangul LV + T -> LVT
    if (HANGUL_SBASE..HANGUL_SBASE + HANGUL_SCOUNT).contains(&a)
        && ((a - HANGUL_SBASE) % HANGUL_TCOUNT == 0)
        && (HANGUL_TBASE + 1..HANGUL_TBASE + HANGUL_TCOUNT).contains(&b)
    {
        return Some(a + (b - HANGUL_TBASE));
    }
    for &(pre, lead, comb) in CANONICAL_PAIRS {
        if lead == a && comb == b {
            return Some(pre);
        }
    }
    None
}

pub fn normalize_utf32(cps: &[u32], form: NormForm) -> Vec<u32> {
    let compat = matches!(form, NormForm::Nfkc | NormForm::Nfkd);
    let compose = matches!(form, NormForm::Nfc | NormForm::Nfkc);

    let mut decomp = Vec::with_capacity(cps.len() + 8);
    for &cp in cps {
        decompose_recursive(cp, compat, &mut decomp);
    }
    canonical_order(&mut decomp);

    if !compose || decomp.is_empty() {
        return decomp;
    }

    let mut out = Vec::with_capacity(decomp.len());
    let mut starter_idx: Option<usize> = None;
    let mut last_ccc: u8 = 0;

    for cp in decomp {
        let ccc = combining_class(cp);
        if let Some(s_idx) = starter_idx {
            let blocked = (last_ccc != 0 && last_ccc >= ccc) || (last_ccc != 0 && ccc == 0);
            if !blocked {
                if let Some(composed) = compose_pair(out[s_idx], cp) {
                    out[s_idx] = composed;
                    continue;
                }
            }
        }
        if ccc == 0 {
            starter_idx = Some(out.len());
            last_ccc = 0;
        } else {
            last_ccc = ccc;
        }
        out.push(cp);
    }
    out
}

pub fn normalize_utf16(units: &[u16], form: NormForm) -> Result<Vec<u16>, CodecError> {
    let cps = utf16_to_utf32(units)?;
    let norm = normalize_utf32(&cps, form);
    utf32_to_utf16(&norm)
}

// ============================================================================
// UAX #9 Unicode Bidirectional Algorithm
// ============================================================================

pub const UBIDI_DEFAULT_LTR: u8 = 0xFE;
pub const UBIDI_DEFAULT_RTL: u8 = 0xFF;
pub const UBIDI_MAX_EXPLICIT_LEVEL: u8 = 125;
pub const UBIDI_DO_MIRRORING: u16 = 2;
pub const UBIDI_REMOVE_BIDI_CONTROLS: u16 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum BidiDir {
    Ltr = 0,
    Rtl = 1,
    Mixed = 2,
    Neutral = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct VisualRun {
    pub logical_start: usize,
    pub length: usize,
    pub level: u8,
}

#[derive(Clone, Debug)]
pub struct BidiParagraph {
    pub text: Vec<u16>,
    pub para_level: u8,
    pub levels: Vec<u8>,
    pub visual_runs: Vec<VisualRun>,
}

fn decode_utf16_at(units: &[u16], idx: usize) -> (u32, usize) {
    let u = units[idx];
    if (0xD800..=0xDBFF).contains(&u) && idx + 1 < units.len() {
        let t = units[idx + 1];
        if (0xDC00..=0xDFFF).contains(&t) {
            let cp = 0x10000 + (((u - 0xD800) as u32) << 10) + ((t - 0xDC00) as u32);
            return (cp, 2);
        }
    }
    (u as u32, 1)
}

fn first_strong_level(units: &[u16], default_rtl: bool) -> u8 {
    let mut i = 0usize;
    let mut isolate_depth = 0usize;
    while i < units.len() {
        let (cp, step) = decode_utf16_at(units, i);
        i += step;
        match char_direction(cp) {
            BidiClass::LRI | BidiClass::RLI | BidiClass::FSI => isolate_depth += 1,
            BidiClass::PDI => {
                if isolate_depth > 0 {
                    isolate_depth -= 1;
                }
            }
            BidiClass::L if isolate_depth == 0 => return 0,
            BidiClass::R | BidiClass::AL if isolate_depth == 0 => return 1,
            _ => {}
        }
    }
    if default_rtl { 1 } else { 0 }
}

impl BidiParagraph {
    pub fn new() -> Self {
        Self {
            text: Vec::new(),
            para_level: 0,
            levels: Vec::new(),
            visual_runs: Vec::new(),
        }
    }

    pub fn set_para(&mut self, units: &[u16], requested_level: u8) {
        self.text.clear();
        self.text.extend_from_slice(units);

        let base_level = match requested_level {
            UBIDI_DEFAULT_LTR => first_strong_level(units, false),
            UBIDI_DEFAULT_RTL => first_strong_level(units, true),
            lvl => lvl & 1,
        };
        self.para_level = base_level;

        let n = units.len();
        if n == 0 {
            self.levels.clear();
            self.visual_runs.clear();
            return;
        }

        // Initial per-UChar BidiClass & codepoint array (surrogate trail shares lead's class).
        let mut orig_classes = vec![BidiClass::ON; n];
        let mut classes = vec![BidiClass::ON; n];
        let mut cps = vec![0u32; n];
        let mut i = 0usize;
        while i < n {
            let (cp, step) = decode_utf16_at(units, i);
            let cls = char_direction(cp);
            for k in 0..step {
                orig_classes[i + k] = cls;
                classes[i + k] = cls;
                cps[i + k] = cp;
            }
            i += step;
        }

        // X1..X8: explicit embedding, override, and isolate stack
        #[derive(Clone, Copy)]
        struct StackEntry {
            level: u8,
            override_cls: Option<BidiClass>,
            isolate: bool,
        }
        let mut stack = Vec::with_capacity(16);
        stack.push(StackEntry {
            level: base_level,
            override_cls: None,
            isolate: false,
        });
        let mut levels = vec![base_level; n];
        let mut valid_isolates = 0usize;

        let mut idx = 0usize;
        while idx < n {
            let cls = orig_classes[idx];
            let cur = *stack.last().unwrap();
            match cls {
                BidiClass::RLE | BidiClass::RLO | BidiClass::RLI => {
                    let next_odd = (cur.level + 1) | 1;
                    let is_iso = cls == BidiClass::RLI;
                    let ov = if cls == BidiClass::RLO {
                        Some(BidiClass::R)
                    } else {
                        None
                    };
                    if is_iso {
                        levels[idx] = cur.level;
                        if let Some(o) = cur.override_cls {
                            classes[idx] = o;
                        } else {
                            classes[idx] = BidiClass::ON;
                        }
                    } else {
                        levels[idx] = cur.level;
                        classes[idx] = BidiClass::BN;
                    }
                    if next_odd <= UBIDI_MAX_EXPLICIT_LEVEL {
                        if is_iso {
                            valid_isolates += 1;
                        }
                        stack.push(StackEntry {
                            level: next_odd,
                            override_cls: ov,
                            isolate: is_iso,
                        });
                    }
                }
                BidiClass::LRE | BidiClass::LRO | BidiClass::LRI | BidiClass::FSI => {
                    let want_rtl = if cls == BidiClass::FSI {
                        first_strong_level(&units[idx + 1..], false) == 1
                    } else {
                        false
                    };
                    let next_lvl = if want_rtl {
                        (cur.level + 1) | 1
                    } else {
                        (cur.level + 2) & !1
                    };
                    let is_iso = matches!(cls, BidiClass::LRI | BidiClass::FSI);
                    let ov = if cls == BidiClass::LRO {
                        Some(BidiClass::L)
                    } else {
                        None
                    };
                    levels[idx] = cur.level;
                    if is_iso {
                        classes[idx] = cur.override_cls.unwrap_or(BidiClass::ON);
                    } else {
                        classes[idx] = BidiClass::BN;
                    }
                    if next_lvl <= UBIDI_MAX_EXPLICIT_LEVEL {
                        if is_iso {
                            valid_isolates += 1;
                        }
                        stack.push(StackEntry {
                            level: next_lvl,
                            override_cls: ov,
                            isolate: is_iso,
                        });
                    }
                }
                BidiClass::PDI => {
                    if valid_isolates > 0 {
                        while stack.len() > 1 && !stack.last().unwrap().isolate {
                            stack.pop();
                        }
                        if stack.len() > 1 {
                            stack.pop();
                        }
                        valid_isolates -= 1;
                    }
                    let after = *stack.last().unwrap();
                    levels[idx] = after.level;
                    classes[idx] = after.override_cls.unwrap_or(BidiClass::ON);
                }
                BidiClass::PDF => {
                    if !cur.isolate && stack.len() > 1 {
                        stack.pop();
                    }
                    let after = *stack.last().unwrap();
                    levels[idx] = after.level;
                    classes[idx] = BidiClass::BN;
                }
                BidiClass::B => {
                    levels[idx] = base_level;
                    stack.truncate(1);
                    valid_isolates = 0;
                }
                _ => {
                    levels[idx] = cur.level;
                    if let Some(o) = cur.override_cls {
                        if cls != BidiClass::BN {
                            classes[idx] = o;
                        }
                    }
                }
            }
            idx += 1;
        }

        // Weak rules W1..W7
        // W1: NSM -> type of preceding character (or embedding direction at start)
        let mut prev_for_nsm = if (base_level & 1) != 0 {
            BidiClass::R
        } else {
            BidiClass::L
        };
        for j in 0..n {
            if classes[j] == BidiClass::BN {
                continue;
            }
            if classes[j] == BidiClass::NSM {
                classes[j] = prev_for_nsm;
            } else {
                prev_for_nsm = classes[j];
            }
        }

        // W2: EN -> AN when last strong was AL; W3: AL -> R
        let mut last_strong = BidiClass::ON;
        for j in 0..n {
            match classes[j] {
                BidiClass::L | BidiClass::R => last_strong = classes[j],
                BidiClass::AL => {
                    last_strong = BidiClass::AL;
                    classes[j] = BidiClass::R;
                }
                BidiClass::EN if last_strong == BidiClass::AL => {
                    classes[j] = BidiClass::AN;
                }
                _ => {}
            }
        }

        // W4: ES between EN-EN -> EN; CS between EN-EN -> EN or AN-AN -> AN
        for j in 1..n.saturating_sub(1) {
            if classes[j] == BidiClass::ES
                && classes[j - 1] == BidiClass::EN
                && classes[j + 1] == BidiClass::EN
            {
                classes[j] = BidiClass::EN;
            } else if classes[j] == BidiClass::CS {
                if classes[j - 1] == BidiClass::EN && classes[j + 1] == BidiClass::EN {
                    classes[j] = BidiClass::EN;
                } else if classes[j - 1] == BidiClass::AN && classes[j + 1] == BidiClass::AN {
                    classes[j] = BidiClass::AN;
                }
            }
        }

        // W5: sequence of ET adjacent to EN -> EN
        for j in 0..n {
            if classes[j] == BidiClass::ET {
                let mut left_en = j > 0 && classes[j - 1] == BidiClass::EN;
                if !left_en {
                    let mut k = j;
                    while k < n && (classes[k] == BidiClass::ET || classes[k] == BidiClass::BN) {
                        k += 1;
                    }
                    if k < n && classes[k] == BidiClass::EN {
                        left_en = true;
                    }
                }
                if left_en {
                    classes[j] = BidiClass::EN;
                }
            }
        }

        // W6: remaining ES, ET, CS -> ON
        for cls in &mut classes {
            if matches!(*cls, BidiClass::ES | BidiClass::ET | BidiClass::CS) {
                *cls = BidiClass::ON;
            }
        }

        // W7: EN after strong L -> L
        let mut last_lr = if (base_level & 1) == 0 {
            BidiClass::L
        } else {
            BidiClass::R
        };
        for j in 0..n {
            match classes[j] {
                BidiClass::L | BidiClass::R => last_lr = classes[j],
                BidiClass::EN if last_lr == BidiClass::L => classes[j] = BidiClass::L,
                _ => {}
            }
        }

        // N1 & N2: Neutral resolution per level run
        let norm_strong = |c: BidiClass| -> Option<BidiClass> {
            match c {
                BidiClass::L => Some(BidiClass::L),
                BidiClass::R | BidiClass::EN | BidiClass::AN => Some(BidiClass::R),
                _ => None,
            }
        };

        let mut j = 0usize;
        while j < n {
            if matches!(classes[j], BidiClass::ON | BidiClass::WS | BidiClass::S | BidiClass::B) {
                let run_lvl = levels[j];
                let emb_dir = if (run_lvl & 1) == 0 {
                    BidiClass::L
                } else {
                    BidiClass::R
                };
                let mut prev_dir = emb_dir;
                let mut p = j;
                while p > 0 {
                    p -= 1;
                    if levels[p] != run_lvl {
                        break;
                    }
                    if classes[p] == BidiClass::BN {
                        continue;
                    }
                    if let Some(sd) = norm_strong(classes[p]) {
                        prev_dir = sd;
                        break;
                    }
                }
                let mut end = j + 1;
                while end < n
                    && levels[end] == run_lvl
                    && matches!(
                        classes[end],
                        BidiClass::ON | BidiClass::WS | BidiClass::S | BidiClass::B | BidiClass::BN
                    )
                {
                    end += 1;
                }
                let next_dir = if end < n && levels[end] == run_lvl {
                    norm_strong(classes[end]).unwrap_or(emb_dir)
                } else {
                    emb_dir
                };
                let resolved = if prev_dir == next_dir {
                    prev_dir
                } else {
                    emb_dir
                };
                for slot in &mut classes[j..end] {
                    if *slot != BidiClass::BN {
                        *slot = resolved;
                    }
                }
                j = end;
            } else {
                j += 1;
            }
        }

        // I1 & I2: Implicit levels
        for k in 0..n {
            let lvl = levels[k];
            if (lvl & 1) == 0 {
                match classes[k] {
                    BidiClass::R => levels[k] = lvl + 1,
                    BidiClass::AN | BidiClass::EN => levels[k] = lvl + 2,
                    _ => {}
                }
            } else if matches!(classes[k], BidiClass::L | BidiClass::EN | BidiClass::AN) {
                levels[k] = lvl + 1;
            }
        }

        // L1: Reset paragraph/segment separators and trailing whitespace to `base_level`
        let mut trail_ws = true;
        for k in (0..n).rev() {
            match orig_classes[k] {
                BidiClass::B | BidiClass::S => {
                    levels[k] = base_level;
                    trail_ws = true;
                }
                BidiClass::WS
                | BidiClass::BN
                | BidiClass::LRE
                | BidiClass::RLE
                | BidiClass::LRO
                | BidiClass::RLO
                | BidiClass::PDF
                | BidiClass::LRI
                | BidiClass::RLI
                | BidiClass::FSI
                | BidiClass::PDI => {
                    if trail_ws {
                        levels[k] = base_level;
                    }
                }
                _ => {
                    trail_ws = false;
                }
            }
        }

        // Keep surrogate trail level identical to surrogate lead
        let mut s = 0usize;
        while s + 1 < n {
            if (0xD800..=0xDBFF).contains(&units[s]) && (0xDC00..=0xDFFF).contains(&units[s + 1]) {
                levels[s + 1] = levels[s];
                s += 2;
            } else {
                s += 1;
            }
        }

        self.visual_runs = compute_visual_runs(&levels);
        self.levels = levels;
    }

    pub fn direction(&self) -> BidiDir {
        if self.levels.is_empty() {
            return if (self.para_level & 1) == 0 {
                BidiDir::Ltr
            } else {
                BidiDir::Rtl
            };
        }
        let first_parity = self.levels[0] & 1;
        for &lvl in &self.levels[1..] {
            if (lvl & 1) != first_parity {
                return BidiDir::Mixed;
            }
        }
        if first_parity == 0 {
            BidiDir::Ltr
        } else {
            BidiDir::Rtl
        }
    }

    pub fn logical_run(&self, pos: usize) -> (usize, u8) {
        if pos >= self.levels.len() {
            return (self.levels.len(), self.para_level);
        }
        let lvl = self.levels[pos];
        let mut end = pos + 1;
        while end < self.levels.len() && self.levels[end] == lvl {
            end += 1;
        }
        (end, lvl)
    }

    pub fn write_reordered(&self, options: u16) -> Vec<u16> {
        let do_mirror = (options & UBIDI_DO_MIRRORING) != 0;
        let remove_ctrl = (options & UBIDI_REMOVE_BIDI_CONTROLS) != 0;
        let mut out = Vec::with_capacity(self.text.len());

        for run in &self.visual_runs {
            let slice = &self.text[run.logical_start..run.logical_start + run.length];
            // Decode into codepoints so surrogate pairs stay intact when reversing an RTL run!
            let mut cps = Vec::with_capacity(slice.len());
            let mut k = 0usize;
            while k < slice.len() {
                let (cp, step) = decode_utf16_at(slice, k);
                cps.push(cp);
                k += step;
            }
            if (run.level & 1) != 0 {
                cps.reverse();
            }
            for mut cp in cps {
                if remove_ctrl
                    && matches!(
                        cp,
                        0x061C | 0x200E..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069
                    )
                {
                    continue;
                }
                if do_mirror && (run.level & 1) != 0 {
                    cp = char_mirror(cp);
                }
                push_utf16(&mut out, cp);
            }
        }
        out
    }
}

pub fn reorder_visual_indices(levels: &[u8]) -> Vec<usize> {
    let mut map: Vec<usize> = (0..levels.len()).collect();
    if levels.is_empty() {
        return map;
    }
    let mut max_lvl = 0u8;
    let mut min_odd = u8::MAX;
    for &l in levels {
        if l > max_lvl {
            max_lvl = l;
        }
        if (l & 1) != 0 && l < min_odd {
            min_odd = l;
        }
    }
    if min_odd == u8::MAX {
        return map;
    }
    let mut lvl = max_lvl;
    while lvl >= min_odd {
        let mut start = 0usize;
        while start < levels.len() {
            if levels[map[start]] >= lvl {
                let mut end = start + 1;
                while end < levels.len() && levels[map[end]] >= lvl {
                    end += 1;
                }
                map[start..end].reverse();
                start = end;
            } else {
                start += 1;
            }
        }
        if lvl == 0 {
            break;
        }
        lvl -= 1;
    }
    map
}

fn compute_visual_runs(levels: &[u8]) -> Vec<VisualRun> {
    if levels.is_empty() {
        return Vec::new();
    }
    let mut runs = Vec::new();
    let mut i = 0usize;
    while i < levels.len() {
        let lvl = levels[i];
        let mut end = i + 1;
        while end < levels.len() && levels[end] == lvl {
            end += 1;
        }
        runs.push(VisualRun {
            logical_start: i,
            length: end - i,
            level: lvl,
        });
        i = end;
    }
    let run_levels: Vec<u8> = runs.iter().map(|r| r.level).collect();
    let order = reorder_visual_indices(&run_levels);
    order.into_iter().map(|idx| runs[idx]).collect()
}

// ============================================================================
// UAX #14 / #29 Break Iteration (Grapheme / Word / Line / Sentence)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(i32)]
pub enum BreakKind {
    Character = 0,
    Word = 1,
    Line = 2,
    Sentence = 3,
}

#[derive(Clone, Copy, Debug)]
pub struct Boundary {
    pub offset: usize,
    pub status: i32,
}

fn is_extending_grapheme(cp: u32) -> bool {
    is_non_spacing_mark(cp)
        || is_combining_spacing_mark(cp)
        || is_enclosing_mark(cp)
        || cp == 0x200D
        || (0x1F3FB..=0x1F3FF).contains(&cp)
}

pub fn compute_breaks(units: &[u16], kind: BreakKind) -> Vec<Boundary> {
    let mut bounds = Vec::with_capacity(units.len() + 1);
    bounds.push(Boundary {
        offset: 0,
        status: 0,
    });
    if units.is_empty() {
        return bounds;
    }

    // Decode into `(cp, utf16_start, utf16_end)` items
    let mut items = Vec::with_capacity(units.len());
    let mut idx = 0usize;
    while idx < units.len() {
        let (cp, step) = decode_utf16_at(units, idx);
        items.push((cp, idx, idx + step));
        idx += step;
    }

    match kind {
        BreakKind::Character => {
            let mut k = 0usize;
            while k < items.len() {
                let (cp, _, mut end_u16) = items[k];
                // CRLF stays one grapheme cluster (GB3)
                if cp == 0x000D && k + 1 < items.len() && items[k + 1].0 == 0x000A {
                    end_u16 = items[k + 1].2;
                    k += 2;
                } else if cp == 0x000D || cp == 0x000A {
                    k += 1;
                } else {
                    k += 1;
                    while k < items.len() {
                        let next_cp = items[k].0;
                        // ZWJ emoji sequence or combining mark stays attached
                        if items[k - 1].0 == 0x200D || is_extending_grapheme(next_cp) {
                            end_u16 = items[k].2;
                            k += 1;
                        } else {
                            break;
                        }
                    }
                }
                bounds.push(Boundary {
                    offset: end_u16,
                    status: 0,
                });
            }
        }
        BreakKind::Word => {
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum WCat {
                Letter,
                Number,
                Space,
                Other,
            }
            let classify = |cp: u32| -> WCat {
                let ct = char_type(cp);
                if matches!(
                    ct,
                    U_UPPERCASE_LETTER
                        | U_LOWERCASE_LETTER
                        | U_TITLECASE_LETTER
                        | U_MODIFIER_LETTER
                        | U_OTHER_LETTER
                ) || script_of(cp) == USCRIPT_HAN
                {
                    WCat::Letter
                } else if matches!(ct, U_DECIMAL_DIGIT_NUMBER | U_LETTER_NUMBER | U_OTHER_NUMBER) {
                    WCat::Number
                } else if matches!(
                    ct,
                    U_SPACE_SEPARATOR | U_LINE_SEPARATOR | U_PARAGRAPH_SEPARATOR
                ) || matches!(cp, 0x0009 | 0x000A | 0x000D)
                {
                    WCat::Space
                } else {
                    WCat::Other
                }
            };

            let mut k = 0usize;
            while k < items.len() {
                let (cp, _, mut end_u16) = items[k];
                let cat = classify(cp);
                let is_cjk = matches!(
                    script_of(cp),
                    USCRIPT_HAN | USCRIPT_HIRAGANA | USCRIPT_KATAKANA
                );
                k += 1;
                while k < items.len() {
                    let ncp = items[k].0;
                    if is_extending_grapheme(ncp) {
                        end_u16 = items[k].2;
                        k += 1;
                        continue;
                    }
                    if is_cjk {
                        break;
                    }
                    let ncat = classify(ncp);
                    let next_cjk = matches!(
                        script_of(ncp),
                        USCRIPT_HAN | USCRIPT_HIRAGANA | USCRIPT_KATAKANA
                    );
                    if !next_cjk
                        && ((cat == WCat::Letter && matches!(ncat, WCat::Letter | WCat::Number))
                            || (cat == WCat::Number && matches!(ncat, WCat::Number | WCat::Letter))
                            || (cat == WCat::Space && ncat == WCat::Space))
                    {
                        end_u16 = items[k].2;
                        k += 1;
                    } else if cat == WCat::Letter
                        && matches!(ncp, 0x0027 | 0x2019)
                        && k + 1 < items.len()
                        && classify(items[k + 1].0) == WCat::Letter
                    {
                        // MidLetter apostrophe inside words ("don't")
                        end_u16 = items[k + 1].2;
                        k += 2;
                    } else {
                        break;
                    }
                }
                let status = match cat {
                    WCat::Letter => 200, // UBRK_WORD_LETTER
                    WCat::Number => 100, // UBRK_WORD_NUMBER
                    _ => 0,              // UBRK_WORD_NONE
                };
                bounds.push(Boundary {
                    offset: end_u16,
                    status,
                });
            }
        }
        BreakKind::Line => {
            let mut k = 0usize;
            while k < items.len() {
                let (cp, _, mut end_u16) = items[k];
                if cp == 0x000D && k + 1 < items.len() && items[k + 1].0 == 0x000A {
                    bounds.push(Boundary {
                        offset: items[k + 1].2,
                        status: 100, // UBRK_LINE_HARD
                    });
                    k += 2;
                    continue;
                }
                if matches!(cp, 0x000A | 0x000D | 0x0085 | 0x2028 | 0x2029) {
                    bounds.push(Boundary {
                        offset: end_u16,
                        status: 100,
                    });
                    k += 1;
                    continue;
                }
                let is_ideo = east_asian_width(cp) == U_EA_WIDE
                    || east_asian_width(cp) == U_EA_FULLWIDTH;
                k += 1;
                while k < items.len() {
                    let ncp = items[k].0;
                    if is_extending_grapheme(ncp) {
                        end_u16 = items[k].2;
                        k += 1;
                        continue;
                    }
                    // Trailing spaces attach to preceding word before soft break (LB18)
                    if matches!(ncp, 0x0020 | 0x0009) {
                        end_u16 = items[k].2;
                        k += 1;
                        while k < items.len() && matches!(items[k].0, 0x0020 | 0x0009) {
                            end_u16 = items[k].2;
                            k += 1;
                        }
                        break;
                    }
                    if matches!(ncp, 0x000A | 0x000D | 0x0085 | 0x2028 | 0x2029) {
                        break;
                    }
                    if cp == 0x002D {
                        break;
                    }
                    if is_ideo {
                        // Closing punctuation stays attached to ideograph
                        if matches!(
                            char_type(ncp),
                            U_END_PUNCTUATION | U_OTHER_PUNCTUATION | U_FINAL_PUNCTUATION
                        ) {
                            end_u16 = items[k].2;
                            k += 1;
                        }
                        break;
                    }
                    let next_ideo = east_asian_width(ncp) == U_EA_WIDE
                        || east_asian_width(ncp) == U_EA_FULLWIDTH;
                    if next_ideo {
                        break;
                    }
                    end_u16 = items[k].2;
                    k += 1;
                    if items[k - 1].0 == 0x002D {
                        break;
                    }
                }
                bounds.push(Boundary {
                    offset: end_u16,
                    status: 0, // UBRK_LINE_SOFT
                });
            }
        }
        BreakKind::Sentence => {
            let mut k = 0usize;
            while k < items.len() {
                let mut end_u16 = items[k].2;
                let term = matches!(items[k].0, 0x002E | 0x0021 | 0x003F | 0x3002 | 0xFF01 | 0xFF1F);
                let hard_nl = matches!(items[k].0, 0x000A | 0x2029);
                k += 1;
                if term {
                    while k < items.len()
                        && (matches!(
                            char_type(items[k].0),
                            U_END_PUNCTUATION | U_FINAL_PUNCTUATION | U_SPACE_SEPARATOR
                        ) || matches!(items[k].0, 0x0022 | 0x0027 | 0x0020 | 0x0009))
                    {
                        end_u16 = items[k].2;
                        k += 1;
                    }
                    bounds.push(Boundary {
                        offset: end_u16,
                        status: 0,
                    });
                } else if hard_nl {
                    bounds.push(Boundary {
                        offset: end_u16,
                        status: 0,
                    });
                } else if k == items.len() {
                    bounds.push(Boundary {
                        offset: end_u16,
                        status: 0,
                    });
                }
            }
        }
    }

    if bounds.last().map(|b| b.offset) != Some(units.len()) {
        bounds.push(Boundary {
            offset: units.len(),
            status: 0,
        });
    }
    bounds
}

// ============================================================================
// Charset Conversion (`ucnv_*`)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharsetKind {
    Utf8,
    Ascii,
    Latin1,
    Utf16Le,
    Utf16Be,
    Utf32Le,
    Utf32Be,
}

impl CharsetKind {
    pub fn from_name(name: &str) -> Option<Self> {
        let mut norm = String::with_capacity(name.len());
        for b in name.bytes() {
            if b.is_ascii_alphanumeric() {
                norm.push((b.to_ascii_lowercase()) as char);
            }
        }
        match norm.as_str() {
            "" | "utf8" => Some(Self::Utf8),
            "ascii" | "usascii" | "ansi341968" => Some(Self::Ascii),
            "iso88591" | "latin1" | "l1" | "cp819" | "ibm819" => Some(Self::Latin1),
            "utf16" | "utf16le" => Some(Self::Utf16Le),
            "utf16be" => Some(Self::Utf16Be),
            "utf32" | "utf32le" => Some(Self::Utf32Le),
            "utf32be" => Some(Self::Utf32Be),
            _ => None,
        }
    }

    pub fn canonical_cstr(self) -> &'static [u8] {
        match self {
            Self::Utf8 => b"UTF-8\0",
            Self::Ascii => b"US-ASCII\0",
            Self::Latin1 => b"ISO-8859-1\0",
            Self::Utf16Le => b"UTF-16LE\0",
            Self::Utf16Be => b"UTF-16BE\0",
            Self::Utf32Le => b"UTF-32LE\0",
            Self::Utf32Be => b"UTF-32BE\0",
        }
    }

    pub fn min_max_char_size(self) -> (i8, i8) {
        match self {
            Self::Utf8 => (1, 4),
            Self::Ascii | Self::Latin1 => (1, 1),
            Self::Utf16Le | Self::Utf16Be => (2, 4),
            Self::Utf32Le | Self::Utf32Be => (4, 4),
        }
    }

    pub fn decode_to_utf16(self, bytes: &[u8]) -> Result<Vec<u16>, CodecError> {
        match self {
            Self::Utf8 => utf8_to_utf16(bytes),
            Self::Ascii => {
                let mut out = Vec::with_capacity(bytes.len());
                for &b in bytes {
                    if b >= 0x80 {
                        return Err(CodecError::InvalidChar);
                    }
                    out.push(b as u16);
                }
                Ok(out)
            }
            Self::Latin1 => Ok(bytes.iter().map(|&b| b as u16).collect()),
            Self::Utf16Le => {
                if bytes.len() % 2 != 0 {
                    return Err(CodecError::TruncatedChar);
                }
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let _ = utf16_to_utf32(&units)?;
                Ok(units)
            }
            Self::Utf16Be => {
                if bytes.len() % 2 != 0 {
                    return Err(CodecError::TruncatedChar);
                }
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                let _ = utf16_to_utf32(&units)?;
                Ok(units)
            }
            Self::Utf32Le => {
                if bytes.len() % 4 != 0 {
                    return Err(CodecError::TruncatedChar);
                }
                let cps: Vec<u32> = bytes
                    .chunks_exact(4)
                    .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                utf32_to_utf16(&cps)
            }
            Self::Utf32Be => {
                if bytes.len() % 4 != 0 {
                    return Err(CodecError::TruncatedChar);
                }
                let cps: Vec<u32> = bytes
                    .chunks_exact(4)
                    .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                utf32_to_utf16(&cps)
            }
        }
    }

    pub fn encode_from_utf16(self, units: &[u16]) -> Result<Vec<u8>, CodecError> {
        match self {
            Self::Utf8 => utf16_to_utf8(units),
            Self::Ascii => {
                let cps = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(cps.len());
                for cp in cps {
                    if cp >= 0x80 {
                        return Err(CodecError::InvalidChar);
                    }
                    out.push(cp as u8);
                }
                Ok(out)
            }
            Self::Latin1 => {
                let cps = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(cps.len());
                for cp in cps {
                    if cp > 0xFF {
                        return Err(CodecError::InvalidChar);
                    }
                    out.push(cp as u8);
                }
                Ok(out)
            }
            Self::Utf16Le => {
                let _ = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(units.len() * 2);
                for &u in units {
                    out.extend_from_slice(&u.to_le_bytes());
                }
                Ok(out)
            }
            Self::Utf16Be => {
                let _ = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(units.len() * 2);
                for &u in units {
                    out.extend_from_slice(&u.to_be_bytes());
                }
                Ok(out)
            }
            Self::Utf32Le => {
                let cps = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(cps.len() * 4);
                for cp in cps {
                    out.extend_from_slice(&cp.to_le_bytes());
                }
                Ok(out)
            }
            Self::Utf32Be => {
                let cps = utf16_to_utf32(units)?;
                let mut out = Vec::with_capacity(cps.len() * 4);
                for cp in cps {
                    out.extend_from_slice(&cp.to_be_bytes());
                }
                Ok(out)
            }
        }
    }
}
