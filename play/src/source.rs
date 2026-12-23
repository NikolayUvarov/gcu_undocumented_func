//! What `play` plays (268-APP-0255): a WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus or Apple Lossless (MP4) file in memory, read as
//! stereo frames of 24-bit samples at the file's own rate. More channels are mixed down to two; each format is an adapter that sees only the file's bytes.
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use crate::level::{Level, Levels};
use mind::{alac, flac, mp3, mp4, ogg, opus, vorbis};

/// Why a file is not played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Format, Channels, Wav(&'static str), Flac(flac::Error), Mp3(mp3::Error), Vorbis(vorbis::Error), Opus(opus::ogg::Error), Mp4(alac::Error) }

impl Refusal {
    pub fn describe(self) -> &'static str {
        match self {
            Refusal::Format => "not a format play reads (WAV, FLAC, MP3, Ogg Vorbis, Ogg Opus, Apple Lossless)",
            Refusal::Channels => "it has more than eight channels",
            Refusal::Wav(why) => why,
            Refusal::Flac(error) => error.describe(),
            Refusal::Mp3(error) => error.describe(),
            Refusal::Vorbis(error) => error.describe(),
            Refusal::Opus(error) => error.describe(),
            Refusal::Mp4(error) => error.describe(),
        }
    }
}

/// A WAV file's samples: PCM of 8, 16, 24 or 32 bits, or 32-bit floating point.
pub struct Wav<'a> { data: &'a [u8], rate: u32, channels: usize, width: usize, float: bool, position: usize }

fn u16_at(bytes: &[u8], at: usize) -> usize { u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize }
fn u32_at(bytes: &[u8], at: usize) -> usize { u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize }

impl<'a> Wav<'a> {
    const EMPTY: Self = Wav { data: &[], rate: 1, channels: 1, width: 1, float: false, position: 0 };

    /// The `fmt ` chunk (PCM 1, floating point 3, or either in WAVE_FORMAT_EXTENSIBLE) before `data`; other chunks
    /// are passed. A `data` size past the file's end (a streamed WAV) is cut to the file.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, &'static str> {
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" { return Err("not a WAV file"); }
        let (mut at, mut format) = (12usize, None);
        while at + 8 <= bytes.len() {
            let (id, size, body) = (&bytes[at..at + 4], u32_at(bytes, at + 4), at + 8);
            match id {
                b"fmt " => {
                    if size < 16 || body + 16 > bytes.len() { return Err("its fmt chunk is cut short"); }
                    let mut tag = u16_at(bytes, body);
                    if tag == 0xFFFE {
                        if size < 40 || body + 26 > bytes.len() { return Err("its extensible format is cut short"); }
                        tag = u16_at(bytes, body + 24);
                    }
                    let (channels, rate, align, bits) = (u16_at(bytes, body + 2), u32_at(bytes, body + 4) as u32, u16_at(bytes, body + 12), u16_at(bytes, body + 14));
                    let float = match (tag, bits) { (1, 8 | 16 | 24 | 32) => false, (3, 32) => true, (1 | 3, _) => return Err("its sample width is not one play reads"), _ => return Err("its samples are compressed") };
                    if !(1..=8).contains(&channels) || !(1_000..=768_000).contains(&rate) || align != channels * bits / 8 { return Err("its format chunk is inconsistent"); }
                    format = Some((rate, channels, bits / 8, float));
                }
                b"data" => {
                    let (rate, channels, width, float) = format.ok_or("its data comes before its format")?;
                    let length = size.min(bytes.len() - body) / (channels * width) * (channels * width);
                    return Ok(Self { data: &bytes[body..body + length], rate, channels, width, float, position: 0 });
                }
                _ => {}
            }
            at = body.saturating_add(size).saturating_add(size & 1);
        }
        Err(if format.is_some() { "it has no data" } else { "it has no format chunk" })
    }

    pub fn frames(&self) -> usize { self.data.len() / (self.channels * self.width) }

    fn sample(&self, frame: usize, channel: usize) -> i32 {
        let at = (frame * self.channels + channel) * self.width;
        let b = &self.data[at..at + self.width];
        match (self.width, self.float) {
            (1, _) => (b[0] as i32 - 128) << 16,
            (2, _) => (i16::from_le_bytes([b[0], b[1]]) as i32) << 8,
            (3, _) => i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8,
            (_, false) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) >> 8,
            (_, true) => float24(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        }
    }
}

/// An IEEE 754 single times 2^23, rounded and held to 24 bits, in integers (programs have no floating point unit).
pub fn float24(bits: u32) -> i32 {
    let (negative, exponent, fraction) = (bits >> 31 == 1, ((bits >> 23) & 0xFF) as i32, (bits & 0x7F_FFFF) as i64);
    let magnitude = match exponent {
        0 => 0,
        255 if fraction != 0 => 0,
        // The value is mantissa × 2^(exponent - 150), so times 2^23 it is mantissa × 2^(exponent - 127).
        _ if exponent >= 128 => 1 << 24,
        _ if exponent < 87 => 0,
        _ => { let shift = 127 - exponent; ((fraction | 0x80_0000) + (1 << shift >> 1)) >> shift }
    };
    if negative { (-magnitude).max(-LIMIT as i64 - 1) as i32 } else { magnitude.min(LIMIT as i64) as i32 }
}

/// Full scale of a 24-bit sample.
pub const LIMIT: i32 = (1 << 23) - 1;

/// A file being played: its adapter and where it is.
pub enum Source<'a> {
    Wav(Wav<'a>),
    Flac { decoder: flac::Decoder<'a>, block: Option<flac::Block>, at: usize, done: bool },
    /// Frame numbers count from the stream's first sample, the decoder's delay included; the file's frames are the
    /// decoder's `total` from its `skip` (268-APP-0256).
    Mp3 { decoder: mp3::Decoder<'a>, block: Option<mp3::Block>, at: usize, done: bool },
    /// Block positions count from the stream's first decoded sample; the file's frames are the decoder's `total` from
    /// its `skip`, as the granule positions place them (268-APP-0257).
    Vorbis { decoder: vorbis::Decoder<'a>, block: Option<vorbis::Block>, at: usize, done: bool },
    /// The same for Ogg Opus at 48 kHz, its pre-skip as the skip (268-APP-0258).
    Opus { decoder: opus::ogg::Decoder<'a>, block: Option<opus::ogg::Block>, at: usize, done: bool },
    /// Apple Lossless in MP4 (268-APP-0267).
    Alac { decoder: alac::Decoder<'a>, block: Option<alac::Block>, at: usize, done: bool },
    /// Several Ogg streams, one after another in a file.
    Chain(Box<Chain<'a>>),
}

/// The most links of a chained file played.
pub const LINKS: usize = 1000;

/// The most letters of a link's title, artist and album kept.
const TAGS: usize = 240;

/// A stream of a chained file: where it begins in the file and in the sound, its length, its title, artist and album, and
/// its level by track and by album.
struct Link { from: usize, first: u64, frames: u64, tags: String, levels: [Level; 2] }

impl Link {
    fn new(from: usize, first: u64, source: &Source) -> Self {
        Self { from, first, frames: source.frames(), tags: source.tags().chars().take(TAGS).collect(), levels: [Levels::Track, Levels::Album].map(|levels| source.level(levels, 0)) }
    }
}

/// A chained Ogg file (268-APP-0266), as files put together or a recorded radio stream are: its streams of one rate are
/// played as one sound. One decoder is open at a time, that of the link being read.
pub struct Chain<'a> { bytes: &'a [u8], quota: usize, links: Vec<Link>, at: usize, source: Source<'a>, skipped: u32, left_out: usize }

impl<'a> Chain<'a> {
    // `source`, the first link, and those from `next` on: each is opened for its length, beside the first within one quota.
    fn new(bytes: &'a [u8], quota: usize, source: Source<'a>, next: usize) -> Source<'a> {
        let mut links = alloc::vec![Link::new(0, 0, &source)];
        let (mut next, mut left_out, rate) = (Some(next), 0, source.rate());
        let beside = quota.saturating_sub(source.memory());
        while let Some(from) = next {
            let link = if links.len() < LINKS { Source::ogg(&bytes[from..], beside).ok().filter(|(link, _)| link.rate() == rate) } else { None };
            next = match link {
                Some((link, after)) => {
                    let first = links.last().map_or(0, |last| last.first + last.frames);
                    if link.frames() > 0 { links.push(Link::new(from, first, &link)); }
                    ogg::next_link(bytes, from + after, false)
                }
                None => { left_out += 1; ogg::next_link(bytes, from, true) }
            };
        }
        Source::Chain(Box::new(Self { bytes, quota, links, at: 0, source, skipped: 0, left_out }))
    }

    // Goes to the start of link `at`; false when there is none.
    fn enter(&mut self, at: usize) -> bool {
        let Some(link) = self.links.get(at) else { return false };
        self.skipped += self.source.skipped();
        self.source = Source::Wav(Wav::EMPTY); // its memory first
        let opened = Source::ogg(&self.bytes[link.from..], self.quota);
        self.at = at;
        opened.map(|(source, _)| self.source = source).is_ok()
    }

    // The link that holds `frame`, the last one past the end.
    fn holding(&self, frame: u64) -> usize { self.links.partition_point(|link| link.first <= frame).saturating_sub(1) }
}

/// Where the ID3v2 tags at the start of a file end.
fn past_id3(bytes: &[u8]) -> usize {
    let mut at = 0;
    while bytes.len() >= at + 10 && &bytes[at..at + 3] == b"ID3" && bytes[at + 6..at + 10].iter().all(|&b| b < 0x80) {
        let size = bytes[at + 6..at + 10].iter().fold(0usize, |value, &b| value << 7 | b as usize);
        at += 10 + size + if bytes[at + 5] & 0x10 != 0 { 10 } else { 0 };
    }
    at.min(bytes.len())
}

impl<'a> Source<'a> {
    /// The adapter the file's first bytes name (past ID3v2 tags, which FLAC and MP3 files may begin with; anything
    /// else is tried as MP3, whose frames may follow other bytes); a decoder within `quota` bytes.
    pub fn open(bytes: &'a [u8], quota: usize) -> Result<Self, Refusal> {
        if bytes.starts_with(b"RIFF") { return Wav::parse(bytes).map(Source::Wav).map_err(Refusal::Wav); }
        if bytes.starts_with(b"OggS") {
            let (first, after) = Self::ogg(bytes, quota)?;
            return Ok(match ogg::next_link(bytes, after, false) { Some(next) => Chain::new(bytes, quota, first, next), None => first });
        }
        if bytes[past_id3(bytes)..].starts_with(b"fLaC") {
            return flac::Decoder::new(bytes, quota).map(|decoder| Source::Flac { decoder, block: None, at: 0, done: false }).map_err(Refusal::Flac);
        }
        if mp4::is_mp4(bytes) {
            return alac::Decoder::new(bytes, quota).map(|decoder| Source::Alac { decoder, block: None, at: 0, done: false }).map_err(Refusal::Mp4);
        }
        match mp3::Decoder::new(bytes, quota) {
            Ok(decoder) => Ok(Source::Mp3 { decoder, block: None, at: 0, done: false }),
            Err(mp3::Error::NotMp3) => Err(Refusal::Format),
            Err(error) => Err(Refusal::Mp3(error)),
        }
    }

    // The first Vorbis or Opus stream in Ogg pages, and where it ends.
    fn ogg(bytes: &'a [u8], quota: usize) -> Result<(Self, usize), Refusal> {
        let decoder = match vorbis::Decoder::new(bytes, quota) {
            Err(vorbis::Error::Opus) => {
                let decoder = opus::ogg::Decoder::new(bytes, quota).map_err(Refusal::Opus)?;
                let after = decoder.after();
                return Ok((Source::Opus { decoder, block: None, at: 0, done: false }, after));
            }
            other => other.map_err(Refusal::Vorbis)?,
        };
        if decoder.info().channels > 8 { return Err(Refusal::Channels); }
        let after = decoder.after();
        Ok((Source::Vorbis { decoder, block: None, at: 0, done: false }, after))
    }

    // What an Ogg decoder takes of its quota.
    fn memory(&self) -> usize { match self { Source::Vorbis { decoder, .. } => decoder.info().memory, Source::Opus { decoder, .. } => decoder.info().memory, _ => 0 } }

    /// The streams of a chained file that play, and those left out: of another rate, damaged, or past `LINKS`.
    pub fn links(&self) -> (usize, usize) { if let Source::Chain(chain) = self { (chain.links.len(), chain.left_out) } else { (1, 0) } }
    /// The stream that the sound read last is of.
    pub fn link(&self) -> usize { if let Source::Chain(chain) = self { chain.at } else { 0 } }
    /// The stream that `frame` is in.
    pub fn link_at(&self, frame: u64) -> usize { if let Source::Chain(chain) = self { chain.holding(frame) } else { 0 } }
    /// How loud stream `link` is to play, from its tags as `levels` asks.
    pub fn level(&self, levels: Levels, link: usize) -> Level {
        match (self, levels) {
            (Source::Chain(_), Levels::Off) => Level::default(),
            (Source::Chain(chain), levels) => chain.links.get(link).map_or(Level::default(), |link| link.levels[(levels == Levels::Album) as usize]),
            _ => Level::of(levels, matches!(self, Source::Opus { .. }), |name| self.tag(name)),
        }
    }
    /// The title, artist and album of stream `link`, those there are.
    pub fn link_tags(&self, link: usize) -> String { if let Source::Chain(chain) = self { chain.links.get(link).map_or(String::new(), |link| link.tags.clone()) } else { self.tags() } }
    fn tags(&self) -> String { ["TITLE", "ARTIST", "ALBUM"].into_iter().filter_map(|name| self.tag(name)).collect::<Vec<_>>().join(" — ") }

    pub fn kind(&self) -> &'static str {
        match self { Source::Chain(chain) => chain.source.kind(), Source::Wav(_) => "WAV", Source::Flac { .. } => "FLAC", Source::Mp3 { .. } => "MP3", Source::Vorbis { .. } | Source::Opus { .. } => "OGG", Source::Alac { .. } => "ALAC" }
    }
    pub fn rate(&self) -> u32 {
        match self {
            Source::Chain(chain) => chain.source.rate(),
            Source::Wav(w) => w.rate,
            Source::Flac { decoder, .. } => decoder.info().rate,
            Source::Mp3 { decoder, .. } => decoder.info().rate,
            Source::Vorbis { decoder, .. } => decoder.info().rate,
            Source::Opus { .. } => 48_000,
            Source::Alac { decoder, .. } => decoder.info().rate,
        }
    }
    pub fn channels(&self) -> usize {
        match self {
            Source::Chain(chain) => chain.source.channels(),
            Source::Wav(w) => w.channels,
            Source::Flac { decoder, .. } => decoder.info().channels as usize,
            Source::Mp3 { decoder, .. } => decoder.info().channels as usize,
            Source::Vorbis { decoder, .. } => decoder.info().channels as usize,
            Source::Opus { decoder, .. } => decoder.info().channels as usize,
            Source::Alac { decoder, .. } => decoder.info().channels as usize,
        }
    }
    /// The samples' width as stored; an MP3's, a Vorbis and an Opus stream's are decoded to 24 bits.
    pub fn bits(&self) -> u32 {
        match self {
            Source::Wav(w) => if w.float { 32 } else { w.width as u32 * 8 },
            Source::Flac { decoder, .. } => decoder.info().bits as u32,
            Source::Alac { decoder, .. } => decoder.info().bits as u32,
            Source::Mp3 { .. } | Source::Vorbis { .. } | Source::Opus { .. } | Source::Chain(_) => 24,
        }
    }
    pub fn float(&self) -> bool { matches!(self, Source::Wav(w) if w.float) }
    /// How the samples are stored: "16 bits", "32 bits float", "MPEG-1 Layer III 128 kbit/s", "MPEG-2 Layer III VBR 52 kbit/s",
    /// "Vorbis 112 kbit/s", "Opus 96 kbit/s".
    pub fn detail(&self) -> String {
        match self {
            Source::Chain(chain) => chain.source.detail(),
            Source::Mp3 { decoder, .. } => {
                let info = decoder.info();
                let version = match info.version { 1 => "1", 2 => "2", _ => "2.5" };
                alloc::format!("MPEG-{} Layer III {}{} kbit/s", version, if info.variable { "VBR " } else { "" }, info.kbps)
            }
            Source::Vorbis { decoder, .. } => match decoder.info().kbps { 0 => String::from("Vorbis"), kbps => alloc::format!("Vorbis {} kbit/s", kbps) },
            Source::Opus { decoder, .. } => match decoder.info().kbps { 0 => String::from("Opus"), kbps => alloc::format!("Opus {} kbit/s", kbps) },
            _ => alloc::format!("{} bits{}", self.bits(), if self.float() { " float" } else { "" }),
        }
    }
    /// Frames in the file; 0 when the file does not say.
    pub fn frames(&self) -> u64 {
        match self {
            Source::Chain(chain) => chain.links.last().map_or(0, |last| last.first + last.frames),
            Source::Wav(w) => w.frames() as u64,
            Source::Flac { decoder, .. } => decoder.info().total,
            Source::Mp3 { decoder, .. } => decoder.info().total,
            Source::Vorbis { decoder, .. } => decoder.info().total,
            Source::Opus { decoder, .. } => decoder.info().total,
            Source::Alac { decoder, .. } => decoder.info().total,
        }
    }
    /// Frames that failed their checks and were skipped (MP3: and granules whose bits did not decode; Ogg Vorbis: pages
    /// lost and packets dropped; Ogg Opus: and packets concealed; Apple Lossless: played as silence).
    pub fn skipped(&self) -> u32 {
        match self {
            Source::Chain(chain) => chain.skipped + chain.source.skipped(),
            Source::Wav(_) => 0,
            Source::Flac { decoder, .. } => decoder.skipped,
            Source::Mp3 { decoder, .. } => decoder.skipped + decoder.damaged,
            Source::Vorbis { decoder, .. } => decoder.skipped + decoder.lost(),
            Source::Opus { decoder, .. } => decoder.skipped + decoder.lost(),
            Source::Alac { decoder, .. } => decoder.damaged,
        }
    }
    pub fn tag(&self, name: &str) -> Option<String> {
        match self {
            Source::Chain(chain) => chain.source.tag(name),
            Source::Wav(_) => None,
            Source::Flac { decoder, .. } => decoder.comment(name).filter(|v| !v.is_empty()).map(String::from),
            Source::Mp3 { decoder, .. } => decoder.tag(name),
            Source::Vorbis { decoder, .. } => decoder.tag(name).filter(|v| !v.is_empty()),
            Source::Opus { decoder, .. } => decoder.tag(name).filter(|v| !v.is_empty()),
            Source::Alac { decoder, .. } => decoder.tag(name).filter(|v| !v.is_empty()).map(String::from),
        }
    }

    /// The cover in its tags as it is stored, a JPEG or PNG as a rule (268-APP-0264).
    pub fn picture(&self) -> Option<Cow<'a, [u8]>> {
        // Of the FLAC picture block in Ogg's comments, the picture.
        let within = |mut block: Vec<u8>| {
            let data = flac::Picture::parse(&block)?.data;
            let (from, length) = (data.as_ptr() as usize - block.as_ptr() as usize, data.len());
            block.truncate(from + length);
            block.drain(..from);
            Some(Cow::Owned(block))
        };
        match self {
            Source::Chain(chain) => chain.source.picture(),
            Source::Wav(_) => None,
            Source::Flac { decoder, .. } => decoder.picture().map(|picture| Cow::Borrowed(picture.data)),
            Source::Mp3 { decoder, .. } => decoder.picture(),
            Source::Vorbis { decoder, .. } => decoder.picture().and_then(within),
            Source::Opus { decoder, .. } => decoder.picture().and_then(within),
            Source::Alac { decoder, .. } => decoder.picture().map(Cow::Borrowed),
        }
    }

    /// Stereo frames (left, right) into `out`; 0 at the end. Those of one call are of one stream of a
    /// chained file, that of `link`.
    pub fn read(&mut self, out: &mut [i32]) -> usize {
        let wanted = out.len() / 2;
        let mut made = 0;
        let mut frame = [0i32; 8];
        while made < wanted {
            match self {
                Source::Chain(chain) => {
                    made = chain.source.read(out);
                    if made > 0 || !chain.enter(chain.at + 1) { break; }
                }
                Source::Wav(w) => {
                    let n = (w.frames() - w.position).min(wanted - made);
                    if n == 0 { break; }
                    for i in 0..n {
                        for (c, s) in frame[..w.channels].iter_mut().enumerate() { *s = w.sample(w.position + i, c); }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..w.channels]);
                    }
                    w.position += n;
                    made += n;
                }
                Source::Flac { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_frame();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    let n = (current.samples - *at).min(wanted - made);
                    let channels = decoder.info().channels as usize;
                    let shift = current.bits as i32 - 24;
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() {
                            let v = decoder.samples(c)[*at + i];
                            *s = if shift >= 0 { v >> shift } else { v << -shift };
                        }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..channels]);
                    }
                    *at += n;
                    made += n;
                }
                Source::Alac { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_block();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    let n = (current.samples - *at).min(wanted - made);
                    let (channels, shift) = (decoder.info().channels as usize, decoder.info().bits as i32 - 24);
                    let weights = if channels == 4 { BACK } else { MIX[channels] };
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() {
                            let v = decoder.samples(c)[*at + i];
                            *s = if shift >= 0 { v >> shift } else { v << -shift };
                        }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = mix(&frame[..channels], weights);
                    }
                    *at += n;
                    made += n;
                }
                Source::Mp3 { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_frame();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    // The decoder's delay before the file's first frame, and the encoder's padding after its last.
                    let (begin, end) = (decoder.info().skip as u64, decoder.info().skip as u64 + decoder.info().total);
                    let here = current.first + *at as u64;
                    if here < begin { *at = (begin - current.first).min(current.samples as u64) as usize; continue; }
                    if here >= end { *done = true; break; }
                    let n = (current.samples - *at).min(wanted - made).min((end - here) as usize);
                    let channels = decoder.info().channels as usize;
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() { *s = decoder.samples(c)[*at + i]; }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..channels]);
                    }
                    *at += n;
                    made += n;
                }
                Source::Vorbis { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_block();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    // Samples before the first granule position's start, and after the last one's end.
                    let (begin, end) = (decoder.info().skip as u64, decoder.info().skip as u64 + decoder.info().total);
                    let here = current.first + *at as u64;
                    if here < begin { *at = (begin - current.first).min(current.samples as u64) as usize; continue; }
                    if here >= end { *done = true; break; }
                    let n = (current.samples - *at).min(wanted - made).min((end - here) as usize);
                    let channels = decoder.info().channels as usize;
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() { *s = decoder.samples(c)[*at + i]; }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..channels]);
                    }
                    *at += n;
                    made += n;
                }
                Source::Opus { decoder, block, at, done } => {
                    if *done { break; }
                    let Some(current) = block.filter(|b| *at < b.samples) else {
                        *block = decoder.next_block();
                        *at = 0;
                        if block.is_none() { *done = true; }
                        continue;
                    };
                    // The pre-skip, and samples after the last granule position's end.
                    let (begin, end) = (decoder.info().skip as u64, decoder.info().skip as u64 + decoder.info().total);
                    let here = current.first + *at as u64;
                    if here < begin { *at = (begin - current.first).min(current.samples as u64) as usize; continue; }
                    if here >= end { *done = true; break; }
                    let n = (current.samples - *at).min(wanted - made).min((end - here) as usize);
                    let channels = decoder.info().channels as usize;
                    for i in 0..n {
                        for (c, s) in frame[..channels].iter_mut().enumerate() { *s = decoder.sample(*at + i, c); }
                        (out[(made + i) * 2], out[(made + i) * 2 + 1]) = stereo(&frame[..channels]);
                    }
                    *at += n;
                    made += n;
                }
            }
        }
        made
    }

    /// Goes to `frame` (the end when past it); the frame it is at.
    pub fn seek(&mut self, frame: u64) -> u64 {
        match self {
            Source::Chain(chain) => {
                let at = chain.holding(frame);
                if at != chain.at { chain.enter(at); }
                let first = chain.links[at].first;
                first + chain.source.seek(frame - first)
            }
            Source::Wav(w) => { w.position = (frame as usize).min(w.frames()); w.position as u64 }
            Source::Flac { decoder, block, at, done } => match decoder.seek(frame) {
                Some(found) => { *block = Some(found); *at = (frame - found.first) as usize; *done = false; frame }
                None => { *block = None; *done = true; decoder.info().total }
            },
            Source::Alac { decoder, block, at, done } => match decoder.seek(frame) {
                Some(found) => { *block = Some(found); *at = (frame - found.first) as usize; *done = false; frame }
                None => { *block = None; *done = true; decoder.info().total }
            },
            Source::Mp3 { decoder, block, at, done } => {
                let (skip, total) = (decoder.info().skip as u64, decoder.info().total);
                match decoder.seek(skip + frame.min(total)) {
                    Some(found) if frame < total => { *block = Some(found); *at = (skip + frame - found.first) as usize; *done = false; frame }
                    _ => { *block = None; *done = true; total }
                }
            }
            Source::Vorbis { decoder, block, at, done } => {
                let (skip, total) = (decoder.info().skip as u64, decoder.info().total);
                match decoder.seek(skip + frame.min(total)) {
                    Some(found) if frame < total => { *block = Some(found); *at = (skip + frame - found.first) as usize; *done = false; frame }
                    _ => { *block = None; *done = true; total }
                }
            }
            Source::Opus { decoder, block, at, done } => {
                let (skip, total) = (decoder.info().skip as u64, decoder.info().total);
                match decoder.seek(skip + frame.min(total)) {
                    Some(found) if frame < total => { *block = Some(found); *at = (skip + frame - found.first) as usize; *done = false; frame }
                    _ => { *block = None; *done = true; total }
                }
            }
        }
    }
}

// Weights in Q14 of each channel to the left and right, in FLAC's and WAV's order for 3 to 8 channels: the front left
// and right, the centre at -3 dB to both, the LFE left out, the surrounds at -3 dB to their side, the back centre at -6 dB.
const H: i32 = 11_585; // 0.7071
const F: i32 = 16_384; // 1.0
const Q: i32 = 8_192; // 0.5
const MIX: [&[(i32, i32)]; 9] = [
    &[], &[], &[],
    &[(F, 0), (0, F), (H, H)],
    &[(F, 0), (0, F), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (Q, Q), (H, 0), (0, H)],
    &[(F, 0), (0, F), (H, H), (0, 0), (H, 0), (0, H), (H, 0), (0, H)],
];

/// Those of ALAC's four channels: left, right, centre and back centre, where WAV's four have two behind.
const BACK: &[(i32, i32)] = &[(F, 0), (0, F), (H, H), (Q, Q)];

/// One frame of up to eight channels as left and right, in FLAC's and WAV's order.
pub fn stereo(frame: &[i32]) -> (i32, i32) { mix(frame, MIX[frame.len().min(8)]) }

/// The same by the `weights` of more than two channels; those of each side sum to one, so nothing clips.
fn mix(frame: &[i32], weights: &[(i32, i32)]) -> (i32, i32) {
    match frame.len() {
        1 => (frame[0], frame[0]),
        2 => (frame[0], frame[1]),
        _ => {
            let (mut left, mut right, mut wl, mut wr) = (0i64, 0i64, 0i64, 0i64);
            for (&s, &(l, r)) in frame.iter().zip(weights) { left += s as i64 * l as i64; right += s as i64 * r as i64; wl += l as i64; wr += r as i64; }
            ((left / wl) as i32, (right / wr) as i32)
        }
    }
}

/// A sample count at `rate` as minutes and seconds.
pub fn clock(frames: u64, rate: u32) -> (u64, u64) { let seconds = frames / rate.max(1) as u64; (seconds / 60, seconds % 60) }
