//! The thumbnails of the pictures and videos listed (267-APP-0281): taken from the program's own directory, or made and kept there.
use crate::album::File;
use crate::cache::{self, Shown, Source};
use crate::canvas::GROUND;
use crate::exif::Turn;
use crate::look::paint;
use crate::reading::{Read, Work};
use crate::wire::Ask;
use crate::{files, names};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use mind::fs::own;
use mind::jpeg::Encoder;
use mind::picture::{shrink, Picture};

/// A picture's thumbnail as it lies, or that of a video's first picture, and what is known of it; or why there is none.
pub enum Thumb { Missing, Ready { size: (usize, usize), dots: Vec<u32>, of: Shown, /** Shrunk, for tiles it does not fit in as it is. */ small: Option<Small> }, Bad(String) }

/// A thumbnail's dots at another size.
pub type Small = ((usize, usize), Vec<u32>);

/// The thumbnail at `most`: its own dots, or those shrunk to it, which are kept.
pub fn at<'t>(size: (usize, usize), dots: &'t [u32], small: &'t mut Option<Small>, most: (usize, usize)) -> &'t [u32] {
    if most == size { *small = None; return dots; }
    if small.as_ref().is_none_or(|small| small.0 != most) {
        let mut to = vec![0; most.0 * most.1];
        if shrink(dots, size, most, &mut to).is_ok() { *small = Some((most, to)); }
    }
    small.as_ref().map_or(dots, |small| &small.1)
}

/// How many were made and how many found kept; the one being made, of which file, and the quarters that is turned by.
pub struct Thumbs { encoder: Encoder, pub made: usize, pub kept: usize, pub bad: usize, work: Option<(File, u8, Work)> }

/// The quality they are kept at.
const QUALITY: u8 = 85;

// What a thumbnail has room for before it is turned by hand.
fn room(by_hand: u8) -> (usize, usize) { Turn::default().on(by_hand).size(cache::SIZE) }

fn source(file: &File) -> Source<'_> { Source { path: &file.path, size: file.size, modified: file.modified } }

impl Thumbs {
    pub fn new() -> Self { Self { encoder: Encoder::new(QUALITY), made: 0, kept: 0, bad: 0, work: None } }

    /// That of a file, when it was kept or there can be none; else it is being made from now on.
    pub fn get(&mut self, file: &File, by_hand: u8) -> Option<Thumb> {
        if let Some(thumb) = kept(file) { self.kept += 1; return Some(thumb); }
        let work = if names::is_video(&file.path) { Work::film(&file.path) } else { Work::file(&file.path, Ask::Picture { most: room(by_hand), upright: true }) };
        match work { Ok(work) => { self.work = Some((file.clone(), by_hand, work)); None } Err(why) => Some(self.bad(file, why)) }
    }
    pub fn busy(&self) -> bool { self.work.is_some() }
    /// The one being made is left: it is asked for again.
    pub fn stop(&mut self) { self.work = None; }

    /// Waits for the one being made, so many milliseconds at most.
    pub fn wait(&mut self, ms: u32) -> Option<(File, Thumb)> {
        let (file, by_hand, work) = self.work.take()?;
        let read = match work.wait(ms) { Ok(read) => read, Err(work) => { self.work = Some((file, by_hand, work)); return None; } };
        let thumb = match read.and_then(|read| self.made(&file, read, by_hand)) { Ok(thumb) => { self.made += 1; thumb } Err(why) => self.bad(&file, why) };
        Some((file, thumb))
    }

    fn bad(&mut self, file: &File, why: String) -> Thumb { self.bad += 1; mind::println!("[GALLERY] {}: {}", file.path, why.to_uppercase()); Thumb::Bad(why) }

    fn made(&mut self, file: &File, read: Read, by_hand: u8) -> Result<Thumb, String> {
        let (picture, turn, ms) = match read {
            Read::Film(file, movie, mut frames) => (frames.picture(&file, &movie, movie.picture(0), room(by_hand))?, Turn::default(), (movie.length() / 1000).max(1) as u32),
            Read::Picture(picture, _) => { let turn = picture.exif.turn; (picture, turn, 0) }
        };
        let (turn, held) = (turn.on(by_hand), (picture.width, picture.height));
        let size = turn.size(held);
        let mut dots = vec![0; size.0 * size.1];
        paint(picture.dots(), held, turn, size, (0, 0), &mut dots, size.0, size);
        let of = Shown { size: turn.size(picture.stored), ms };
        if own::given() {
            let mut jpeg = Vec::new();
            self.encoder.encode(&dots, size.0, size.1, size.0, &mut jpeg);
            if let Err(error) = own::write(&cache::name(&file.path), &cache::write(source(file), of, &jpeg)) { mind::println!("[GALLERY] A THUMBNAIL IS NOT KEPT: {:?}", error); }
        }
        Ok(Thumb::Ready { size, dots, of, small: None })
    }
}

fn kept(file: &File) -> Option<Thumb> {
    if !own::given() { return None; }
    let data = files::kept(&cache::name(&file.path), cache::LARGEST)?;
    let (of, jpeg) = cache::read(&data, source(file))?;
    let thumb = Picture::decode(jpeg, GROUND, cache::SIZE, &mut || {}).ok()?;
    Some(Thumb::Ready { size: (thumb.width, thumb.height), dots: thumb.dots, of, small: None })
}

/// The picture at `path` is gone from there.
pub fn forget(path: &str) { if own::given() { let _ = own::remove(&cache::name(path)); } }

/// Removes the oldest thumbnails past the most there may be.
pub fn cut() {
    if !own::given() { return; }
    let mut there = Vec::new();
    let _ = own::list(|entry| if !entry.is_dir && cache::ours(entry.name_str()) { there.push((String::from(entry.name_str()), entry.size, entry.modified)); });
    let (all, over) = (there.len(), cache::over(there));
    for name in &over { let _ = own::remove(name); }
    mind::println!("[GALLERY] {} THUMBNAILS KEPT{}", all - over.len(), if over.is_empty() { String::new() } else { alloc::format!(", {} OF THE OLDEST REMOVED", over.len()) });
}
