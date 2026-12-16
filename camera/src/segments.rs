//! A recording in segments (205-APP-0196 step 2): with `-g seconds` the frames and their sound go into files of that
//! length, and a list names them, a line added as each one is whole. A cut costs at most the segments under way, which
//! `-f` repairs and lists. A time is found through the list and then the segment's own index. A part is exported by
//! copying whole segments under a list of their own. No system calls: tests/camera_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// The list's first words and its version. A list of another version is refused by name (MC-12.4).
pub const MAGIC: &str = "MIND RECORDING";
pub const VERSION: u32 = 1;

/// The recording's picture and sound, said once on the list's first line (`rate` 0: no sound).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head { pub width: u32, pub height: u32, pub fps: u32, pub rate: u32, pub channels: u16 }

/// One whole segment: its file beside the list, its first frame and sample in the whole recording, and how many it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment { pub name: String, pub first_frame: u64, pub frames: u32, pub first_sample: u64, pub samples: u64, pub bytes: u64 }

/// A list read back: its head, its segments, and the bytes of its whole lines (a last line cut short is not among them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List { pub head: Head, pub segments: Vec<Segment>, pub whole: usize }

impl Head {
    /// `MIND RECORDING 1 320X240 10/S SOUND 48000 2`.
    pub fn line(&self) -> String { format!("{} {} {}X{} {}/S SOUND {} {}\n", MAGIC, VERSION, self.width, self.height, self.fps, self.rate, self.channels) }
}

impl Segment {
    /// `rec-001.avi 10 10 48000 48000 291840`: the name, the first frame, the frames, the first sample, the samples, the bytes.
    pub fn line(&self) -> String { format!("{} {} {} {} {} {}\n", self.name, self.first_frame, self.frames, self.first_sample, self.samples, self.bytes) }
}

impl List {
    /// The list as its file holds it.
    pub fn text(&self) -> String { self.segments.iter().fold(self.head.line(), |text, s| text + &s.line()) }

    /// The frames of the whole recording, as its segments count them.
    pub fn frames(&self) -> u64 { self.segments.last().map_or(0, |s| s.first_frame + s.frames as u64) }
}

/// The first sample (of every channel) of frame `frame` at `fps`, with sound at `rate`: where the segments split the sound.
pub fn sample_of(frame: u64, rate: u32, fps: u32) -> u64 { frame * rate as u64 / fps.max(1) as u64 }

/// How many of `samples` samples, the first at `at` in the whole recording, go to each open part, the parts ending at
/// `ends` in order: each takes those before its end, and what is past the last end waits for the part after it.
pub fn shares(mut at: u64, mut samples: u64, ends: &[u64]) -> Vec<u64> {
    ends.iter().map(|&end| { let take = end.saturating_sub(at).min(samples); (at, samples) = (at + take, samples - take); take }).collect()
}

/// Segment `n` of the recording listed at `list`: beside it, the list's name without its extension, a dash and three
/// digits (`data/rec.lst` gives `data/rec-000.avi`).
pub fn segment_path(list: &str, n: usize) -> String {
    let name = list.rfind(['/', ':']).map_or(0, |i| i + 1);
    let stem = list[name..].rfind('.').map_or(list, |dot| &list[..name + dot]);
    format!("{}-{:03}.avi", stem, n)
}

/// A path's file name, as the list names it.
pub fn file_name(path: &str) -> &str { path.rfind(['/', ':']).map_or(path, |i| &path[i + 1..]) }

/// The path of `name` beside the list at `list`.
pub fn beside(list: &str, name: &str) -> String { list.rfind(['/', ':']).map_or_else(|| String::from(name), |i| format!("{}{}", &list[..=i], name)) }

/// A list read back. A last line without its line end (the power gone while it was written) is left out, and `whole`
/// says where it began. Anything else not as written is refused, with the line.
pub fn parse(text: &str) -> Result<List, String> {
    let not_one = || format!("not a recording list ({} {})", MAGIC, VERSION);
    let (first, mut rest) = text.split_once('\n').ok_or_else(not_one)?;
    let mut words = first.strip_prefix(MAGIC).ok_or_else(not_one)?.split(' ').filter(|w| !w.is_empty());
    let version: u32 = words.next().and_then(|w| w.parse().ok()).ok_or_else(not_one)?;
    if version != VERSION { return Err(format!("{} {}: this camera reads version {} only", MAGIC, version, VERSION)); }
    let size = words.next().and_then(|w| w.split_once('X'));
    let fps = words.next().and_then(|w| w.strip_suffix("/S")).and_then(|w| w.parse().ok());
    let sound = words.next().filter(|&w| w == "SOUND");
    let (rate, channels) = (words.next().and_then(|w| w.parse().ok()), words.next().and_then(|w| w.parse().ok()));
    let head = match (size.and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))), fps, sound, rate, channels, words.next()) {
        (Some((width, height)), Some(fps), Some(_), Some(rate), Some(channels), None) if fps > 0 => Head { width, height, fps, rate, channels },
        _ => return Err(format!("line 1: {}", first)),
    };
    let mut list = List { head, segments: Vec::new(), whole: first.len() + 1 };
    while let Some((line, after)) = rest.split_once('\n') {
        let mut words = line.split(' ');
        let name = words.next().filter(|n| !n.is_empty() && !n.contains(['/', ':']));
        let mut number = || words.next().and_then(|w| w.parse::<u64>().ok());
        let (first_frame, frames, first_sample, samples, bytes) = (number(), number(), number(), number(), number());
        match (name, first_frame, frames, first_sample, samples, bytes, words.next()) {
            (Some(name), Some(first_frame), Some(frames), Some(first_sample), Some(samples), Some(bytes), None) if frames <= u32::MAX as u64 =>
                list.segments.push(Segment { name: String::from(name), first_frame, frames: frames as u32, first_sample, samples, bytes }),
            _ => return Err(format!("line {}: {}", list.segments.len() + 2, line)),
        }
        list.whole += line.len() + 1;
        rest = after;
    }
    Ok(list)
}

/// The segment and the frame in it at `ms` milliseconds from the recording's start; None past its end.
pub fn at(list: &List, ms: u64) -> Option<(usize, u32)> {
    let frame = ms * list.head.fps as u64 / 1000;
    let n = list.segments.iter().position(|s| frame >= s.first_frame && frame < s.first_frame + s.frames as u64)?;
    Some((n, (frame - list.segments[n].first_frame) as u32))
}

/// The segments a part from `from` to `to` milliseconds touches, as a range of the list's; empty when none does.
pub fn covering(list: &List, from: u64, to: u64) -> Range<usize> {
    let ms = |frame: u64| frame * 1000 / list.head.fps as u64;
    let first = list.segments.iter().position(|s| ms(s.first_frame + s.frames as u64) > from);
    let last = list.segments.iter().rposition(|s| ms(s.first_frame) < to);
    match (first, last) { (Some(a), Some(b)) if a <= b && from < to => a..b + 1, _ => 0..0 }
}

/// Segments `range` of `list` as a recording of their own listed at `to`: named for it, counted from their first frame
/// and sample.
pub fn export(list: &List, range: Range<usize>, to: &str) -> List {
    let part = &list.segments[range];
    let (frame, sample) = part.first().map_or((0, 0), |s| (s.first_frame, s.first_sample));
    let segments: Vec<Segment> = part.iter().enumerate().map(|(n, s)| Segment {
        name: String::from(file_name(&segment_path(to, n))), first_frame: s.first_frame - frame, first_sample: s.first_sample - sample, ..s.clone()
    }).collect();
    let mut exported = List { head: list.head, segments, whole: 0 };
    exported.whole = exported.text().len();
    exported
}

/// The frame whose picture shows at frame `frame` of a segment whose frames are `frames` (offset, bytes): the last one at
/// or before it with bytes, as an empty frame repeats the one before. None when the segment has none up to there.
pub fn picture_at(frames: &[(u32, u32)], frame: u32) -> Option<u32> {
    (0..=frame.min(frames.len().saturating_sub(1) as u32)).rev().find(|&n| frames.get(n as usize).is_some_and(|f| f.1 > 0))
}
