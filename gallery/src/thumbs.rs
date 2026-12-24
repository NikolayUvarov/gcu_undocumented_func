//! The thumbnails of the pictures and videos listed (267-APP-0281): taken from the program's own directory, or made and kept there.
use crate::album::File;
use crate::cache::{self, Shown, Source};
use crate::canvas::GROUND;
use crate::look::paint;
use crate::turn::Turn;
use crate::{exif, files, film, names};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use mind::fs::own;
use mind::jpeg::Encoder;
use mind::picture::Picture;

/// A picture's thumbnail as it lies, or that of a video's first picture, and what is known of it; or why there is none.
pub enum Thumb { Missing, Ready { size: (usize, usize), dots: Vec<u32>, of: Shown }, Bad(String) }

/// How many were made and how many found kept; the quality they are kept at.
pub struct Thumbs { encoder: Encoder, pub made: usize, pub kept: usize, pub bad: usize }

const QUALITY: u8 = 85;

fn source(file: &File) -> Source<'_> { Source { path: &file.path, size: file.size, modified: file.modified } }

impl Thumbs {
    pub fn new() -> Self { Self { encoder: Encoder::new(QUALITY), made: 0, kept: 0, bad: 0 } }

    pub fn get(&mut self, file: &File) -> Thumb {
        if let Some(thumb) = kept(file) { self.kept += 1; return thumb; }
        match self.make(file) {
            Ok(thumb) => { self.made += 1; thumb }
            Err(why) => { self.bad += 1; mind::println!("[GALLERY] {}: {}", file.path, why.to_uppercase()); Thumb::Bad(why) }
        }
    }

    fn make(&mut self, file: &File) -> Result<Thumb, String> {
        let (picture, turn, ms) = if names::is_video(&file.path) {
            let (file, movie) = film::open(&file.path)?;
            (film::picture(&file, &movie, movie.picture(0), cache::SIZE, &mut Vec::new())?, Turn::default(), (movie.length() / 1000).max(1) as u32)
        } else {
            let data = files::bytes(&file.path)?;
            let turn = exif::read(&data).turn;
            (Picture::decode(&data, GROUND, turn.size(cache::SIZE), &mut || {})?, turn, 0)
        };
        let held = (picture.width, picture.height);
        let size = turn.size(held);
        let mut dots = vec![0; size.0 * size.1];
        paint(&picture.dots, held, turn, size, (0, 0), &mut dots, size.0, size);
        let of = Shown { size: turn.size(picture.stored), ms };
        if own::given() {
            let mut jpeg = Vec::new();
            self.encoder.encode(&dots, size.0, size.1, size.0, &mut jpeg);
            if let Err(error) = own::write(&cache::name(&file.path), &cache::write(source(file), of, &jpeg)) { mind::println!("[GALLERY] A THUMBNAIL IS NOT KEPT: {:?}", error); }
        }
        Ok(Thumb::Ready { size, dots, of })
    }
}

fn kept(file: &File) -> Option<Thumb> {
    if !own::given() { return None; }
    let data = files::kept(&cache::name(&file.path), cache::LARGEST)?;
    let (of, jpeg) = cache::read(&data, source(file))?;
    let thumb = Picture::decode(jpeg, GROUND, cache::SIZE, &mut || {}).ok()?;
    Some(Thumb::Ready { size: (thumb.width, thumb.height), dots: thumb.dots, of })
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
