//! Where a document's addresses lead once it is in another directory (000-APP-0387): its links, and the pictures that stay beside
//! it. What the file it came from says leads from where that is; a thing of the document leads from the file it has now.
use crate::doc::{Document, Format, Id, Origin, Thing};
use crate::pictures::{self, parent, Album, LARGEST};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use mind::package::Files;

/// What the addresses in a file are for.
#[derive(Clone, Debug, Default)]
pub struct Home {
    /// The directory of the file the document came from, once it was saved in another one.
    dir: Option<String>,
    /// How things led from there that say it otherwise now.
    was: BTreeMap<Id, String>,
    /// While it is written: the directory that the file it came from leads from, and the other one that it is written to.
    pub ways: Option<(String, String)>,
}
impl Home {
    /// An address the file itself says, as what is written has it.
    pub fn way(&self, address: &str) -> String { self.ways.as_ref().map_or_else(|| address.into(), |(from, to)| led(address, from, to)) }
}

/// Whether an address says where it leads from anywhere.
pub fn whole(to: &str) -> bool {
    let scheme = to.split(':').next().filter(|scheme| scheme.len() < to.len()).is_some_and(|scheme| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')));
    to.is_empty() || to.starts_with(['#', '/']) || scheme
}

/// An address as it leads from another directory; `was`: that of the document, `dir`: the other one.
pub fn led(address: &str, was: &str, dir: &str) -> String {
    let (file, part) = address.split_at(address.find(['#', '?']).unwrap_or(address.len()));
    // `\\` begins the name of another computer, and `www.` is meant for one in the net.
    if was == dir || whole(file) || file.starts_with("\\\\") || file.get(..4).is_some_and(|begin| begin.eq_ignore_ascii_case("www.")) { return address.into(); }
    let file = file.replace('\\', "/");
    let mut out = pictures::led(&file, was, dir);
    if file.ends_with('/') && !out.ends_with('/') { out.push('/'); }
    out + part
}

/// What was made to lead from elsewhere for as long as the document is written, and is to be as it was then.
#[derive(Default)]
pub struct Led { things: Vec<(Id, String)>, origins: Vec<(usize, Option<Origin>)>, /** What pictures are called that lead otherwise meanwhile. */ pub pictures: BTreeMap<String, String> }

// The address that a thing leads to.
fn address(thing: &mut Thing) -> Option<&mut String> { match thing { Thing::Link { to, .. } => Some(to), Thing::Image { from, .. } => Some(from), _ => None } }

impl Document {
    // Which things say it otherwise in the directory `to`. `file`: the one the document has, and of what kind; `pictures`: those
    // beside it, too, but for some.
    fn elsewhere(&self, file: (&str, Format), to: &str, pictures: Option<&Album>) -> Vec<(Id, String)> {
        let (source, here) = (&self.source, parent(file.0));
        let home = source.home.dir.as_deref().unwrap_or(here);
        let archive = if pictures.is_some() && !source.package.is_empty() { Files::open(&source.package, LARGEST, "").ok() } else { None };
        let beside = |from: &str| !archive.as_ref().is_some_and(|files| files.has(from)) && !source.album.get(from).is_some_and(|taken| taken.brought || taken.bytes.is_some());
        self.things.iter().zip(1..).filter_map(|(thing, id)| {
            let (says, now) = match thing { Thing::Link { to, .. } => (to, to.as_str()), Thing::Image { from, .. } if pictures.is_some_and(|others| !others.contains_key(from)) && beside(from) => (from, source.put(from, file.1)), _ => return None };
            let new = match source.home.was.get(&id) { Some(was) => led(was, home, to), None => led(now, here, to) };
            (new != *says).then_some((id, new))
        }).collect()
    }
    /// Makes it lead from where the file `to` is, for as long as it is written there. `format`: the kind of a file that becomes the
    /// document's own; none: a copy that only its links are led in.
    pub fn leads(&mut self, file: (&str, Format), to: &str, format: Option<Format>) -> Led {
        let mut out = Led::default();
        if file.0.is_empty() { return out; }
        let (here, there) = (parent(file.0), parent(to));
        let home = self.source.home.dir.clone().unwrap_or_else(|| here.into());
        let office = matches!(format, Some(Format::Docx | Format::Odt));
        let ours = format == Some(self.source.format) && (!office || !self.source.package.is_empty());
        // A paragraph of a Markdown text does not stay as it is there if something in it leads elsewhere, nor does one of a .docx
        // file with a link that is a field.
        let mut apart = BTreeSet::new();
        if ours && home != there {
            for (thing, id) in self.things.iter().zip(1..) {
                let says = match (thing, self.source.home.was.get(&id)) {
                    (Thing::Link { .. }, _) if office && (format == Some(Format::Odt) || self.originals.contains_key(&id)) => continue,
                    (Thing::Link { .. }, Some(was)) => was,
                    (Thing::Link { to, .. }, None) if here == home => to,
                    (Thing::Image { .. }, Some(was)) if !office => was,
                    _ => continue,
                };
                if led(says, &home, there) != *says { apart.insert(id); }
            }
            self.source.home.ways = Some((home.clone(), there.into()));
        }
        // A file like the one it came from gets what that says, which is led once it is written.
        for (id, new) in self.elsewhere(file, if ours && office { &home } else { there }, office.then_some(&Album::new())) {
            let Some(says) = address(&mut self.things[id as usize - 1]) else { continue };
            let old = core::mem::replace(says, new.clone());
            if let Thing::Image { .. } = self.things[id as usize - 1] { out.pictures.insert(new, old.clone()); }
            out.things.push((id, old));
        }
        if !apart.is_empty() {
            for (at, paragraph) in self.paragraphs.iter_mut().enumerate() {
                if paragraph.origin.is_some() && paragraph.rich.runs.iter().any(|run| apart.contains(&run.look.link) || apart.contains(&run.look.object)) { out.origins.push((at, paragraph.origin.take())); }
            }
        }
        out
    }
    /// It leads as it did.
    pub fn returns(&mut self, led: Led) {
        for (id, old) in led.things { if let Some(says) = address(&mut self.things[id as usize - 1]) { *says = old; } }
        for (at, origin) in led.origins { self.paragraphs[at].origin = origin; }
        self.source.home.ways = None;
    }
    /// It is in the file `to` from now on, which has the pictures of `album` in it; whether others beside it lead there otherwise.
    pub fn settles(&mut self, file: (&str, Format), to: &str, format: Format, album: &Album) -> bool {
        let (here, there) = (parent(file.0), parent(to));
        if file.0.is_empty() { self.source.home.dir = Some(there.into()); return false; }
        let home = self.source.home.dir.clone().unwrap_or_else(|| here.into());
        let mut pictures = false;
        for (id, new) in self.elsewhere(file, there, (format != Format::Markdown).then_some(album)) {
            let Some(says) = address(&mut self.things[id as usize - 1]) else { continue };
            let old = core::mem::replace(says, new);
            let picture = matches!(self.things[id as usize - 1], Thing::Image { .. });
            let first = led(if picture { self.source.put(&old, file.1) } else { &old }, here, &home);
            self.source.home.was.entry(id).or_insert(first);
            pictures |= picture;
        }
        self.source.home.dir = Some(home);
        pictures
    }
}
