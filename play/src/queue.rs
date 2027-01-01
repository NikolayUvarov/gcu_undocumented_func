//! What `play` plays next (268-APP-0259): the files in their order or shuffled, what repeats, and the files an M3U
//! playlist names; and a list kept as a playlist, with the place in it (268-APP-0260). No system calls:
//! tests/play_host.rs runs it on the host.
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::stretch::{FASTEST, SLOWEST};

/// What starts again: nothing, the whole list, or the file playing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat { #[default] Off, All, One }

/// The order files play in: `order[at]` is the file playing now.
pub struct Queue { order: Vec<usize>, at: usize, pub repeat: Repeat, shuffled: bool, refused: usize }

impl Queue {
    pub fn new(files: usize) -> Self { Self { order: (0..files).collect(), at: 0, repeat: Repeat::Off, shuffled: false, refused: 0 } }
    /// The queue of a kept list at file `index`: in the kept order when that names each file once.
    pub fn kept(kept: &Kept, index: usize) -> Self {
        let mut queue = Self::new(kept.files.len());
        let mut seen = alloc::vec![false; kept.files.len()];
        if kept.order.len() == seen.len() && kept.order.iter().all(|&i| i < seen.len() && !core::mem::replace(&mut seen[i], true)) {
            (queue.order, queue.shuffled) = (kept.order.clone(), true);
        }
        queue.repeat = kept.repeat;
        queue.choose(index);
        queue
    }
    pub fn current(&self) -> Option<usize> { self.order.get(self.at).copied() }
    pub fn shuffled(&self) -> bool { self.shuffled }

    /// Off, the whole list, one file, and off again.
    pub fn turn_repeat(&mut self) { self.repeat = match self.repeat { Repeat::Off => Repeat::All, Repeat::All => Repeat::One, Repeat::One => Repeat::Off }; }

    /// The file played to its end.
    pub fn ended(&mut self) -> Option<usize> { if self.repeat == Repeat::One { self.refused = 0; self.current() } else { self.next() } }

    /// The file `ended` would go to, with nothing moved.
    pub fn after(&self) -> Option<usize> {
        match self.repeat {
            Repeat::One => self.current(),
            _ if self.at + 1 < self.order.len() => self.order.get(self.at + 1).copied(),
            Repeat::All => self.first(),
            Repeat::Off => None,
        }
    }

    /// The file cannot be played: the one after it, and none once every file in turn was refused, so that a list that
    /// repeats does not go round for ever in silence. Every other step comes from a file that played.
    pub fn refused(&mut self) -> Option<usize> {
        self.refused += 1;
        if self.refused >= self.order.len() { return None; }
        self.step()
    }

    /// The file the list begins with.
    pub fn first(&self) -> Option<usize> { self.order.first().copied() }

    /// The next file; past the last one the first again, unless nothing repeats.
    pub fn next(&mut self) -> Option<usize> { self.refused = 0; self.step() }

    fn step(&mut self) -> Option<usize> {
        if self.at + 1 < self.order.len() { self.at += 1; } else if self.repeat == Repeat::Off { return None; } else { self.at = 0; }
        self.current()
    }

    /// The file before; before the first one the last, unless nothing repeats: then the first again.
    pub fn previous(&mut self) -> Option<usize> {
        self.refused = 0;
        if self.at > 0 { self.at -= 1; } else if self.repeat != Repeat::Off { self.at = self.order.len().saturating_sub(1); }
        self.current()
    }

    /// File `index`, picked in the list; the order goes on from it.
    pub fn choose(&mut self, index: usize) -> Option<usize> {
        self.refused = 0;
        self.at = self.order.iter().position(|&i| i == index)?;
        self.current()
    }

    /// Shuffled with the file playing first, so that every other one still comes; or the list's own order again, going
    /// on from the file playing.
    pub fn turn_shuffle(&mut self, seed: u64) {
        let Some(now) = self.current() else { return };
        self.shuffled = !self.shuffled;
        self.order.sort_unstable();
        self.at = now;
        if !self.shuffled { return; }
        self.order.swap(0, now);
        self.at = 0;
        let mut state = seed | 1; // xorshift64: zero would stay zero
        for i in (2..self.order.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            self.order.swap(i, 1 + (state >> 16) as usize % i);
        }
    }
}

/// A list as `play` keeps it to go on later: the files, what repeats, and the order when it is shuffled (else empty).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept { pub files: Vec<String>, pub repeat: Repeat, pub order: Vec<usize> }

// The lines it adds to its playlist; another player passes them over as comments.
const REPEAT: &str = "#MIND-PLAY-REPEAT:";
const ORDER: &str = "#MIND-PLAY-ORDER:";

impl Kept {
    pub fn new(files: &[String], queue: &Queue) -> Self {
        Self { files: files.to_vec(), repeat: queue.repeat, order: if queue.shuffled { queue.order.clone() } else { Vec::new() } }
    }

    /// The list as a playlist's text.
    pub fn text(&self) -> String {
        let mut text = String::from("#EXTM3U\n");
        match self.repeat { Repeat::Off => {} Repeat::All => { let _ = writeln!(text, "{}ALL", REPEAT); } Repeat::One => { let _ = writeln!(text, "{}ONE", REPEAT); } }
        for (i, file) in self.order.iter().enumerate() { let _ = write!(text, "{}{}", if i > 0 { "," } else { ORDER }, file); }
        if !self.order.is_empty() { text.push('\n'); }
        // A name that would read as a comment gets `./` before it.
        for file in &self.files { let _ = writeln!(text, "{}{}", if file.starts_with('#') { "./" } else { "" }, file); }
        text
    }

    /// The list a text gives; None when it names no files. An order that does not fit the files is left out (`Queue::kept`).
    pub fn read(text: &[u8]) -> Option<Self> {
        let (files, _) = playlist("", text);
        if files.is_empty() { return None; }
        let mut kept = Self { files, ..Self::default() };
        for line in text.split(|&b| b == b'\n').filter_map(|line| core::str::from_utf8(line.trim_ascii()).ok()) {
            if let Some(repeat) = line.strip_prefix(REPEAT) {
                kept.repeat = match repeat { "ALL" => Repeat::All, "ONE" => Repeat::One, _ => Repeat::Off };
            } else if let Some(order) = line.strip_prefix(ORDER) {
                kept.order = order.split(',').map(|i| i.parse().unwrap_or(usize::MAX)).collect();
            }
        }
        Some(kept)
    }
}

/// The place in a list as its own small text, written often: the file's number and the second in it.
pub fn place_text(index: usize, second: u64, speed: u32) -> String { alloc::format!("{},{},{}\n", index, second, speed) }

/// The place a text gives in a list of `files`, and the speed; the start at its own speed for one that gives none.
pub fn place_read(text: &[u8], files: usize) -> (usize, u64, u32) {
    let place = |text: &str| { let mut parts = text.trim().split(','); let place = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?); parts.next().is_none().then_some(place) };
    core::str::from_utf8(text).ok().and_then(place).filter(|(index, _, speed)| *index < files && (SLOWEST..=FASTEST).contains(speed)).unwrap_or((0, 0, 100))
}

/// The name of the file a list is kept in, for what the user calls it: 1 to 40 characters a file name takes; None for
/// another name and for the last list's own.
pub fn kept_as(name: &str) -> Option<String> {
    let name = name.trim();
    let fits = (1..=40).contains(&name.chars().count()) && !name.starts_with('.') && !name.ends_with('.')
        && !name.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c));
    (fits && !name.eq_ignore_ascii_case(LAST)).then(|| alloc::format!("{}.m3u8", name))
}

/// The last list's name.
pub const LAST: &str = "last";

/// The most files taken from one playlist.
pub const PLAYLIST_FILES: usize = 4096;

/// What `play` takes from a directory, and `fm` hands to `play`.
pub fn is_sound(name: &str) -> bool { ends(name, &[".wav", ".flac", ".mp3", ".ogg", ".oga", ".opus", ".m4a"]) }
pub fn is_playlist(name: &str) -> bool { ends(name, &[".m3u8", ".m3u"]) }

fn ends(name: &str, kinds: &[&str]) -> bool {
    kinds.iter().any(|kind| name.len() > kind.len() && name.as_bytes()[name.len() - kind.len()..].eq_ignore_ascii_case(kind.as_bytes()))
}

/// The files the playlist at `path` names, and how many of its lines name none `play` can open: an address of a stream,
/// a playlist in a playlist, a line that is not UTF-8, a way out above the volume, or one past PLAYLIST_FILES.
pub fn playlist(path: &str, text: &[u8]) -> (Vec<String>, usize) {
    let (mut files, mut skipped) = (Vec::new(), 0);
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    for line in text.split(|&b| b == b'\n') {
        let line = line.trim_ascii();
        if line.is_empty() || line[0] == b'#' { continue; }
        let named = core::str::from_utf8(line).ok().filter(|l| !l.contains("://") && !is_playlist(l)).and_then(|l| resolve(path, l));
        match named { Some(file) if files.len() < PLAYLIST_FILES => files.push(file), _ => skipped += 1 }
    }
    (files, skipped)
}

/// `name` as a playlist at `path` means it: from the playlist's own directory, unless it names a volume or a root.
fn resolve(path: &str, name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    let volume = |path: &str| path.find(':').filter(|&at| !path[..at].contains('/')).map_or(0, |at| at + 1);
    let (own, rest) = path.split_at(volume(path));
    let (other, named) = name.split_at(volume(&name));
    let rooted = !other.is_empty() || named.starts_with('/');
    let directory = if rooted { "" } else { rest.rsplit_once('/').map_or("", |(directory, _)| directory) };
    let mut parts: Vec<&str> = Vec::new();
    for part in directory.split('/').chain(named.split('/')) {
        match part { "" | "." => {} ".." => { parts.pop()?; } part => parts.push(part) }
    }
    if parts.is_empty() { return None; }
    let mut out = String::from(if other.is_empty() { own } else { other });
    if (if rooted { named } else { rest }).starts_with('/') { out.push('/'); }
    for (i, part) in parts.iter().enumerate() { if i > 0 { out.push('/'); } out.push_str(part); }
    Some(out)
}
