//! One picture on the whole frame (267-APP-0281): fitted, or at a size of its own and moved, turned as its camera says.
use crate::album::File;
use crate::canvas::{Canvas, GROUND};
use crate::exif::{self, Exif};
use crate::files;
use crate::look::{paint, Look};
use crate::turn::Turn;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::picture::{shrunk, Picture};

/// The most dots of a picture held: 24 megapixels, 96 MB. A larger one is held shrunk to so many.
const HELD: usize = 24_000_000;

pub struct View {
    file: File, data: Vec<u8>, picture: Option<Picture>, why: String, exif: Exif, turn: Turn, pub look: Look,
    /** No more dots can be had. */ all: bool,
}

// The most dots held of a picture so large.
fn most((w, h): (usize, usize)) -> (usize, usize) {
    if w * h <= HELD { return (w, h); }
    let across = ((HELD as u64 * w as u64 / h as u64).isqrt() as usize).max(1);
    shrunk((w, h), (across, (HELD / across).max(1)))
}

impl View {
    pub fn open(file: &File, area: (usize, usize)) -> Self {
        let mut view = Self { file: file.clone(), data: Vec::new(), picture: None, why: String::new(), exif: Exif::default(), turn: Turn::default(), look: Look::new((1, 1), area), all: false };
        match files::bytes(&file.path) {
            Ok(data) => view.data = data,
            Err(why) => view.why = why,
        }
        if !view.why.is_empty() { mind::println!("[GALLERY] {}: {}", file.path, view.why.to_uppercase()); return view; }
        view.exif = exif::read(&view.data);
        view.turn = view.exif.turn;
        if let Some((_, stored)) = mind::picture::size(&view.data) { view.look = Look::new(view.turn.size(stored), area); }
        view.sharpen();
        view
    }

    /// Reads as many dots of the picture as it is shown with, if those held are fewer.
    pub fn sharpen(&mut self) {
        if !self.why.is_empty() || self.all { return; }
        let Some((_, stored)) = mind::picture::size(&self.data) else { self.refuse("neither a JPEG, a PNG nor a BMP"); return };
        if stored.0 == 0 || stored.1 == 0 { self.refuse("an empty picture"); return; }
        let (most, wanted) = (most(stored), self.turn.size(self.look.total()));
        if self.picture.as_ref().is_some_and(|picture| picture.width >= wanted.0.min(most.0) && picture.height >= wanted.1.min(most.1)) { return; }
        let to = if self.look.fitted() { self.turn.size(self.look.area()) } else { most };
        // The dots held go first: both may not fit.
        self.picture = None;
        let start = mind::time::monotonic_ns();
        match Picture::decode(&self.data, GROUND, to, &mut || {}) {
            Ok(picture) => {
                self.all = !self.look.fitted() || picture.coarse;
                mind::println!("[GALLERY] {}: {} {}x{}, {}x{} DOTS OF IT READ IN {} MS{}", self.file.path, picture.kind, stored.0, stored.1, picture.width, picture.height, (mind::time::monotonic_ns() - start) / 1_000_000, if picture.coarse { ", DAMAGED" } else { "" });
                self.picture = Some(picture);
            }
            Err(why) => self.refuse(why),
        }
    }

    fn refuse(&mut self, why: &str) { mind::println!("[GALLERY] {}: {}", self.file.path, why.to_uppercase()); self.why = String::from(why); }

    /// Turned on by a quarter, clockwise.
    pub fn turned(&mut self) {
        self.turn = self.turn.on(1);
        if let Some(picture) = &self.picture { self.look.turned(self.turn.size(picture.stored)); }
    }

    /// The picture could be read.
    pub fn there(&self) -> bool { self.picture.is_some() }

    /// The file has another name.
    pub fn renamed(&mut self, file: &File) { self.file = file.clone(); }

    /// Puts the picture into the upper part of the frame, `area` of it; returns the place it took.
    pub fn draw(&mut self, canvas: &mut Canvas, area: (usize, usize)) -> (usize, usize, usize, usize) {
        self.look.resize(area);
        self.sharpen();
        canvas.screen().fill(0, 0, area.0, area.1, GROUND);
        let Some(picture) = &self.picture else {
            let width = (self.why.chars().count() * 8).min(area.0);
            canvas.text((area.0 - width) / 2, area.1 / 2, area.0, &self.why, crate::canvas::TEXT);
            return (0, 0, 0, 0);
        };
        let (x, y, w, h) = self.look.part();
        let stride = canvas.width;
        paint(&picture.dots, (picture.width, picture.height), self.turn, self.look.total(), self.look.from(), &mut canvas.pixels()[y * stride + x..], stride, (w, h));
        (x, y, w, h)
    }

    /// What is said of it: its name, its size and kind, how large it is shown, when and with what it was taken.
    pub fn about(&self) -> String {
        let name = crate::names::part(&self.file.path).1;
        let Some(picture) = &self.picture else { return String::from(name) };
        let size = self.turn.size(picture.stored);
        let mut text = format!("{}   {}×{} {}   {} %", name, size.0, size.1, picture.kind, self.look.percent());
        if picture.coarse { text.push_str(", damaged: an eighth of its size"); }
        if let Some(((year, month, day), (hour, minute, _))) = self.exif.taken { text += &format!("   taken {}-{:02}-{:02} {:02}:{:02}", year, month, day, hour, minute); }
        if !self.exif.camera.is_empty() { text += &format!("   {}", self.exif.camera); }
        text
    }
}
