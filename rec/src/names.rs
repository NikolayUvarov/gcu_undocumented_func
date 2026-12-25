//! The names of recordings and the times said about them (269-APP-0270). No system calls: tests/rec_host.rs.
use alloc::format;
use alloc::string::String;

/// A recording's name without its extension, from the local date and time it began at: `2026-12-13_1423_07`.
pub fn stem((year, month, day): (u32, u32, u32), seconds: u32) -> String {
    format!("{:04}-{:02}-{:02}_{:02}{:02}_{:02}", year, month, day, seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// The name on a machine with no clock: `recording-007`.
pub fn undated(n: usize) -> String { format!("recording-{:03}", n) }

/// What the files a recording may be in end with: the sound as it is, FLAC (269-APP-0272), and Opus (269-APP-0273).
pub const WAV: &str = ".wav";
pub const FLAC: &str = ".flac";
pub const OPUS: &str = ".opus";
pub const KINDS: [&str; 3] = [WAV, FLAC, OPUS];

/// A file's name before its ending, and the ending; None: no recording's.
pub fn split(file: &str) -> Option<(&str, &'static str)> { KINDS.iter().find_map(|&kind| Some((file.strip_suffix(kind)?, kind))) }

/// The kind of files a word stands for, `wav`, `flac` or `opus`.
pub fn kind(word: &str) -> Option<&'static str> { KINDS.into_iter().find(|kind| kind[1..].eq_ignore_ascii_case(word)) }
/// How a kind is called: `WAV`, `FLAC`, `OPUS`.
pub fn called(kind: &str) -> String { kind[1..].to_uppercase() }
/// The kind after `kind`, the first after the last.
pub fn next(kind: &str) -> &'static str { KINDS[KINDS.iter().position(|&k| k == kind).map_or(0, |at| (at + 1) % KINDS.len())] }

/// The file of part `n`, from 1 on: a recording longer than one file goes on in `-2.wav`, `-3.wav`, …
pub fn part(stem: &str, n: usize, kind: &str) -> String { if n <= 1 { format!("{}{}", stem, kind) } else { format!("{}-{}{}", stem, n, kind) } }

/// The file of a recording's marks, beside it.
pub fn notes(file: &str) -> String { format!("{}.json", split(file).map_or(file, |(stem, _)| stem)) }

/// Whether `rec` gives a file such a name: only those are looked into, completed and listed.
pub fn ours(name: &str) -> bool {
    let Some((stem, _)) = split(name) else { return false };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    // A part's number, if there is one, is no part of the name's pattern.
    let after = |rest: &str| rest.is_empty() || rest.strip_prefix('-').is_some_and(digits);
    if let Some(rest) = stem.strip_prefix("recording-") { return rest.get(..3).is_some_and(digits) && after(rest[3..].trim_start_matches(|c: char| c.is_ascii_digit())); }
    let pattern = b"0000-00-00_0000_00";
    stem.len() >= pattern.len() && stem.is_char_boundary(pattern.len())
        && stem.bytes().zip(pattern).all(|(b, p)| if *p == b'0' { b.is_ascii_digit() } else { b == *p }) && after(&stem[pattern.len()..])
}

/// A length of time as typed: `90`, `90s`, `5m` or `2h`, in seconds; at least one.
pub fn time(text: &str) -> Option<u64> {
    let (digits, unit) = match text.as_bytes().last()? { b's' => (&text[..text.len() - 1], 1), b'm' => (&text[..text.len() - 1], 60), b'h' => (&text[..text.len() - 1], 3600), _ => (text, 1) };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None; }
    digits.parse::<u64>().ok()?.checked_mul(unit).filter(|&s| s > 0)
}

/// A time shown: `0:07`, `12:30`, `1:02:03`.
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    if s < 3600 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) }
}

/// The time left in words: `9 min left`, `14 h left`.
pub fn left(seconds: u64) -> String {
    if seconds < 60 { format!("{} s left", seconds) } else if seconds < 6000 { format!("{} min left", seconds / 60) } else { format!("{} h left", seconds / 3600) }
}

/// Bytes in words: `812 KB`, `2.2 MB`, `1.3 GB`.
pub fn size(bytes: u64) -> String {
    let tenths = |unit: u64| format!("{}.{}", bytes / unit, bytes % unit * 10 / unit);
    if bytes < 1 << 20 { format!("{} KB", bytes.div_ceil(1 << 10)) } else if bytes < 1 << 30 { format!("{} MB", tenths(1 << 20)) } else { format!("{} GB", tenths(1 << 30)) }
}

/// Newest first, the parts of one recording in their order: the names' dates and times say which that is.
pub fn order(a: &str, b: &str) -> core::cmp::Ordering {
    fn of(name: &str) -> (&str, usize) {
        let stem = split(name).map_or(name, |(stem, _)| stem);
        // The part's number is past the dated name's 18 characters, or past `recording-` and its number.
        let from = if stem.starts_with("recording-") { 10 } else { stem.len().min(18) };
        match stem.get(from..).and_then(|rest| rest.find('-').map(|at| from + at)) { Some(at) => (&stem[..at], stem[at + 1..].parse().unwrap_or(1)), None => (stem, 1) }
    }
    let ((a, m), (b, n)) = (of(a), of(b));
    b.cmp(a).then(m.cmp(&n))
}

/// `1 mark`, `2 marks`.
pub fn count(n: usize, thing: &str) -> String { format!("{} {}{}", n, thing, if n == 1 { "" } else { "s" }) }

/// Per cent as times: `1`, `1.25`, `0.5`.
pub fn times(percent: u32) -> String {
    let text = format!("{}.{:02}", percent / 100, percent % 100);
    String::from(text.trim_end_matches('0').trim_end_matches('.'))
}
