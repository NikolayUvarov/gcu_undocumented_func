//! How loud a file plays as its tags ask (268-APP-0262), so that files of different loudness sound alike: ReplayGain's
//! gains and peaks (FLAC, Ogg Vorbis, MP3) and Ogg Opus's R128 gains (RFC 7845 section 5.2.1). No system calls:
//! tests/play_host.rs runs it on the host.
use alloc::string::String;
use mind::opus::ogg::gain_factor;

/// Whose gain is taken: nobody's, the file's own, or its album's, which keeps the album's quiet files quiet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Levels { #[default] Off, Track, Album }

impl Levels {
    pub fn turn(self) -> Self { match self { Levels::Off => Levels::Track, Levels::Track => Levels::Album, Levels::Album => Levels::Off } }
    /// Its word, as kept in a file and shown.
    pub fn word(self) -> &'static str { match self { Levels::Off => "off", Levels::Track => "track", Levels::Album => "album" } }
    pub fn read(text: &[u8]) -> Self { match text.trim_ascii() { b"track" => Levels::Track, b"album" => Levels::Album, _ => Levels::Off } }
}

/// 0 dB: every sample as it is.
const ONE: u64 = 1 << 32;
/// ReplayGain 2.0 aims at -18 LUFS and R128 at -23, so an R128 gain gets 5 dB more: one level over all formats.
const R128_TO_REPLAYGAIN: i64 = 5 * 256;
/// No tag makes a file louder by more: 40 dB.
const MOST: i64 = 40 * 256;

/// What is done to a file's samples; gains are in 1/256 dB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// The gain its tags state, None when they state none, and the one its peak leaves room for.
    pub stated: Option<i16>, pub given: i16,
    /// `given` as a factor in Q32.
    factor: u64,
}

impl Default for Level { fn default() -> Self { Self { stated: None, given: 0, factor: ONE } } }

/// A decimal number as millionths, whatever unit follows it; None when there is none, or it has an exponent.
fn millionths(text: &str) -> Option<i64> {
    let text = text.trim_start();
    let (sign, digits) = match text.as_bytes().first()? { b'-' => (-1, &text[1..]), b'+' => (1, &text[1..]), _ => (1, text) };
    let whole = digits.bytes().take_while(u8::is_ascii_digit).count();
    if whole == 0 || whole > 6 { return None; }
    let mut value = digits[..whole].parse::<i64>().ok()?;
    let mut rest = &digits[whole..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let count = fraction.bytes().take_while(u8::is_ascii_digit).count();
        for i in 0..6 { value = value * 10 + fraction.as_bytes()[..count].get(i).map_or(0, |b| (b - b'0') as i64); }
        rest = &fraction[count..];
    } else { value *= 1_000_000; }
    (!rest.starts_with(['e', 'E'])).then_some(sign * value)
}

impl Level {
    /// The level `levels` asks for, from a file's tags by name; an Ogg Opus has R128 gains, any other file ReplayGain's.
    /// A file with the one gain and not the other gives the one it has. A file is never made so loud that its peak
    /// would clip; one that states no peak is taken to reach full scale.
    pub fn of(levels: Levels, opus: bool, tag: impl Fn(&str) -> Option<String>) -> Self {
        let names = match levels { Levels::Off => return Self::default(), Levels::Track => ["TRACK", "ALBUM"], Levels::Album => ["ALBUM", "TRACK"] };
        for name in names {
            let value = |kind: &str| tag(&alloc::format!("{}_{}_{}", if opus { "R128" } else { "REPLAYGAIN" }, name, kind));
            let Some(text) = value("GAIN") else { continue };
            let stated = if opus { text.parse::<i16>().ok().map(|gain| gain as i64 + R128_TO_REPLAYGAIN) } else { millionths(&text).map(|gain| gain * 256 / 1_000_000) };
            let Some(stated) = stated else { continue };
            let stated = stated.clamp(i16::MIN as i64, MOST) as i16;
            let peak = if opus { None } else { value("PEAK").and_then(|text| millionths(&text)).filter(|&peak| peak > 0) }.unwrap_or(1_000_000) as u64;
            let room = (ONE as u128 * 1_000_000 / peak as u128) as u64;
            let given = (i16::MIN..=stated).rev().find(|&gain| gain_factor(gain) <= room).unwrap_or(i16::MIN);
            return Self { stated: Some(stated), given, factor: gain_factor(given) };
        }
        Self::default()
    }

    /// 24-bit samples at this level.
    pub fn apply(&self, samples: &mut [i32]) {
        if self.factor == ONE { return; }
        let factor = (self.factor >> 8) as i64;
        for sample in samples { *sample = ((*sample as i64 * factor + (1 << 23)) >> 24).clamp(-(1 << 23), (1 << 23) - 1) as i32; }
    }

    /// "-6.2 dB"; "+1.3 dB of +4.0" when the peak leaves less than the tags ask for; empty when they ask for nothing.
    pub fn text(&self) -> String {
        let Some(stated) = self.stated else { return String::new() };
        if stated == self.given { alloc::format!("{} dB", decibels(stated)) } else { alloc::format!("{} dB of {}", decibels(self.given), decibels(stated)) }
    }
}

// 1/256 dB to a tenth, with its sign.
fn decibels(gain: i16) -> String {
    let tenths = (gain.unsigned_abs() as u32 * 10 + 128) / 256;
    alloc::format!("{}{}.{}", if tenths == 0 { "" } else if gain < 0 { "-" } else { "+" }, tenths / 10, tenths % 10)
}
