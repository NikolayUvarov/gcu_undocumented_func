#![no_std]
#![no_main]
// gallery: the user's pictures (267-APP-0281), JPEG, PNG, GIF, WebP and BMP, and videos (267-APP-0283), Motion JPEG in AVI: a grid of
// thumbnails, the newest first under the day they were written on, and each one alone, fitted or at a size of its own,
// turned, renamed, put into a trash; a video plays with its sound. It draws pixels, on a screen of its own or in a wm
// window.
extern crate alloc;

mod album;
#[allow(dead_code)] // a press is told by where the pointer went too
#[path = "../../play/src/buttons.rs"]
mod buttons;
mod cache;
mod canvas;
mod clock;
mod files;
mod film;
mod look;
mod moves;
mod names;
#[path = "../../play/src/output.rs"]
mod output;
mod reading;
#[path = "../../rec/src/shelf.rs"]
mod shelf;
mod sound;
mod thumbs;
mod view;
mod wire;

use album::{File, Layout, Order};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use buttons::Buttons;
use canvas::{foot, Canvas, BAR, BRIGHT, DIM, GROUND, LINE, TEXT, TEXT_LINE};
use mind::abi::{BootInfo, POINTER_LEFT, POINTER_RIGHT};
use mind::input::{Input, Pointer};
use mind::keys::{Code, Key};
use mind::{exif, movie, moving, picture};
use mind::tui::widgets::{input_dialog, Buttons as Foot, Edit, InputLine};
use mind::tui::DARK;
use film::{clock, Film};
use thumbs::{Thumb, Thumbs};
use view::View;

// A screen or a window, the user's client of the files, given up for one of the pictures' directory alone, and the
// program's own directory for the thumbnails; one worker, which reads what is in the files.
mind::request!(REQUEST_FILES | REQUEST_OWN, memory: 224, more: more::WORKER);

/// A picture of the slide show stays so long.
const SLIDE_MS: u64 = 5000;
/// Pixels a finger may slip and still press, and the least a swipe goes.
const SLIP: usize = 12;
const SWIPE: isize = 60;
/// Pixels a step of the wheel, an arrow and a page less than whole move by.
const WHEEL: isize = 68;
const ARROW: isize = 64;
/// The line that says where a video is, and how far an arrow goes in it, in microseconds.
const PLACE: usize = 16;
const STEP: i64 = 5_000_000;
/// The most thumbnails held; past them those far from the page go.
const THUMBS: usize = 600;
/// How long a file is waited for before the user is asked again.
const TURN_MS: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act { Open, Throw, Restore, Rename, Order, Trash, Slides, Again, Previous, Next, Larger, Smaller, Fit, Full, Turn, Bars, All, Play, Back, On, FrameBack, FrameOn, Quit }

const GRID: Buttons<Act> = &[("Enter view", Act::Open), ("S slide show", Act::Slides), ("O order", Act::Order), ("N rename", Act::Rename), ("D to the trash", Act::Throw), ("T trash", Act::Trash), ("R look again", Act::Again), ("Q close", Act::Quit)];
const TRASH: Buttons<Act> = &[("Enter view", Act::Open), ("U put back", Act::Restore), ("D remove for good", Act::Throw), ("T pictures", Act::Trash), ("Q close", Act::Quit)];
const VIEW: Buttons<Act> = &[("← before", Act::Previous), ("→ next", Act::Next), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("0 fitted", Act::Fit), ("1 full size", Act::Full), ("R turn", Act::Turn), ("S slide show", Act::Slides), ("N rename", Act::Rename), ("D to the trash", Act::Throw), ("G all", Act::All), ("Q close", Act::Quit)];
const MOVING: Buttons<Act> = &[("← before", Act::Previous), ("→ next", Act::Next), ("P stand or go", Act::Play), (", . by a picture", Act::FrameOn), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("0 fitted", Act::Fit), ("1 full size", Act::Full), ("R turn", Act::Turn), ("S slide show", Act::Slides), ("N rename", Act::Rename), ("D to the trash", Act::Throw), ("G all", Act::All), ("Q close", Act::Quit)];
const FILM: Buttons<Act> = &[("Space play", Act::Play), ("← 5 s back", Act::Back), ("→ 5 s on", Act::On), (", . by a frame", Act::FrameOn), ("PgUp before", Act::Previous), ("PgDn next", Act::Next), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("0 fitted", Act::Fit), ("R turn", Act::Turn), ("N rename", Act::Rename), ("D to the trash", Act::Throw), ("G all", Act::All), ("Q close", Act::Quit)];
const THROWN_FILM: Buttons<Act> = &[("Space play", Act::Play), ("← 5 s back", Act::Back), ("→ 5 s on", Act::On), ("PgUp before", Act::Previous), ("PgDn next", Act::Next), ("U put back", Act::Restore), ("D remove for good", Act::Throw), ("G all", Act::All), ("Q close", Act::Quit)];
const THROWN: Buttons<Act> = &[("← before", Act::Previous), ("→ next", Act::Next), ("+ larger", Act::Larger), ("- smaller", Act::Smaller), ("0 fitted", Act::Fit), ("1 full size", Act::Full), ("U put back", Act::Restore), ("D remove for good", Act::Throw), ("G all", Act::All), ("Q close", Act::Quit)];

/// The button of the pointer as it was pressed: where, where it was last, and whether it moved further than a finger slips.
struct Held { from: (usize, usize), last: (usize, usize), moved: bool }

struct Gallery {
    canvas: Canvas,
    /// Where pictures are looked for, and whether in no directory of theirs; whether closing the picture closes the program.
    dirs: Vec<String>, flat: bool, single: bool,
    pictures: Vec<File>, trash: Vec<File>, in_trash: bool, order: Order,
    /// What is shown of the list, in its order: a thumbnail for each file, how they lie, the one chosen, the first line.
    thumbs: Vec<Thumb>, layout: Layout, chosen: usize, top: usize, making: Thumbs, told: bool,
    view: Option<View>, bars: bool,
    asked: Option<InputLine>, /** The buttons under it. */ foot: Foot, /** The file that goes for good when it is asked for once more. */ sure: Option<String>,
    said: String, held: Option<Held>, /** A video still being read is to play. */ plays: bool, /** When the next picture of the slide show comes; a video plays to its end first. */ slide: Option<u64>,
    /// What the line under a video showed last: whether it plays, the second, and the pixel its place is at.
    at: (bool, u64, usize),
}

fn now_ms() -> u64 { mind::time::monotonic_ns() / 1_000_000 }

mind::entry!(main);
fn main(boot: &'static BootInfo) {
    reading::serve();
    mind::about!("gallery — the pictures and videos there are: JPEG, PNG, GIF, WebP, BMP, and Motion JPEG in AVI.\nUsage: gallery [DIRECTORY|FILE]\nIt shows those of a directory and of the directories in it, the newest first under the day they were written on or, after O, by directory; alone, those in data/photos and data/videos, where camera writes, and in data/media, where screenshot and record do. The arrows choose one, Enter or a press shows it. A picture is fitted into the window; + and - or the wheel make it larger and smaller, 1 shows it at its full size, 0 fitted; the arrows or a drag move what is seen of it, and of a fitted one go to the next and the one before, as PgDn, PgUp and a swipe do; R turns it, S shows all one after another, Tab or a press in the middle hides the buttons, G or Esc goes back to all. The pictures of a moving GIF or WebP follow one another: P makes it stand or go on, . and , go to the next one of them and the one before.\nA video plays with its sound: Space or a press in the middle pauses it, the arrows go 5 s on and back, . and , a frame, a press on the line under it goes to that place.\nN renames a file. D puts it into the trash, a directory beside it, for 30 days; T shows the trash, where U puts it back and D pressed twice removes it for good. The program may write in the directory shown and nowhere else. Its thumbnails are kept in its own directory, and made again when a file changes.");
    let typed = mind::process::args_str().trim();
    // A name with a slash at its end is a directory's, whatever is there.
    let path = if typed.len() > 1 { typed.trim_end_matches('/') } else { typed };
    let mut named = None;
    let (base, dirs) = if path.is_empty() { (files::parent(), files::PLACES.iter().map(|&dir| String::from(dir)).collect()) } else {
        match mind::fs::metadata(path) {
            Ok(there) if there.is_dir => (path, Vec::from([String::from(path)])),
            Ok(_) => { named = Some(path); let dir = names::part(path).0; (dir, Vec::from([String::from(dir)])) }
            Err(error) => { mind::println!("[GALLERY] {}: {:?}", path, error); mind::process::exit_with(1) }
        }
    };
    let writes = files::confine(base);
    let Some(canvas) = Canvas::open(boot, ((boot.width * 3 / 4).clamp(320, 1100), (boot.height * 3 / 4).clamp(240, 760)), "gallery") else { mind::println!("[GALLERY] NO SCREEN"); return };
    let mut gallery = Gallery { canvas, dirs, flat: named.is_some(), single: named.is_some(), pictures: Vec::new(), trash: Vec::new(), in_trash: false, order: Order::Date, thumbs: Vec::new(), layout: Layout::default(), chosen: 0, top: 0, making: Thumbs::new(), told: false,
        view: None, bars: true, asked: None, foot: Foot::default(), sure: None, said: String::new(), held: None, plays: false, slide: None, at: Default::default() };
    if !writes { gallery.said = String::from("this place is only read"); }
    gallery.look();
    thumbs::cut();
    if let Some(path) = named {
        // Its neighbours are the pictures of its directory; one whose name says nothing is shown all the same.
        if !gallery.pictures.iter().any(|file| file.path == path) { if let Ok(file) = files::one(path) { gallery.pictures.push(file); } }
        gallery.arrange(BTreeMap::new());
        gallery.chosen = gallery.files().iter().position(|file| file.path == path).unwrap_or(0);
        gallery.act(Act::Open);
    }
    gallery.run();
    mind::input::pointer(false);
    mind::println!("[GALLERY] DONE");
}

impl Gallery {
    fn files(&self) -> &[File] { if self.in_trash { &self.trash } else { &self.pictures } }
    fn buttons(&self) -> Buttons<Act> { match (self.view.is_some(), self.in_trash) { (false, false) => GRID, (false, true) => TRASH, _ => self.alone() } }
    /// The buttons under a picture alone.
    fn alone(&self) -> Buttons<Act> { match (self.in_trash, self.is_film()) { (false, false) if self.moves() => MOVING, (false, false) => VIEW, (true, false) => THROWN, (false, true) => FILM, (true, true) => THROWN_FILM } }
    /// The chosen one is a video.
    fn is_film(&self) -> bool { self.files().get(self.chosen).is_some_and(|file| names::is_video(&file.path)) }
    /// The one shown alone is a picture that moves.
    fn moves(&self) -> bool { self.view.as_ref().is_some_and(|view| view.moving.is_some()) }
    fn film(&mut self) -> Option<&mut Film> { self.view.as_mut()?.film.as_mut() }
    /// What the grid has of the frame: from under the line at the top to the line said and the buttons.
    fn page(&self) -> usize { self.canvas.height.saturating_sub(LINE + TEXT_LINE + foot(self.buttons(), self.canvas.width)).max(1) }
    /// What a picture has of it.
    fn area(&self) -> (usize, usize) { (self.canvas.width, if self.bars { self.canvas.height.saturating_sub(if self.is_film() { PLACE } else { 0 } + TEXT_LINE + foot(self.alone(), self.canvas.width)).max(1) } else { self.canvas.height }) }

    // The directories by their names; the boot volume's own has none.
    fn places(&self) -> String { self.dirs.iter().map(|dir| if dir.is_empty() { "/" } else { dir.as_str() }).collect::<Vec<_>>().join(", ") }

    // The directories are read, and the lists made anew.
    fn look(&mut self) {
        let mut found = files::Found::default();
        for dir in &self.dirs { files::look(dir, if self.flat { files::DEPTH } else { 0 }, &mut found); }
        let videos = found.pictures.iter().filter(|file| names::is_video(&file.path)).count();
        mind::println!("[GALLERY] {} PICTURES AND {} VIDEOS IN {}, {} IN THE TRASH", found.pictures.len() - videos, videos, self.places(), found.trash.len());
        if found.more { self.said = format!("only the first {} are shown", found.pictures.len()); }
        let had = self.had();
        (self.pictures, self.trash) = (found.pictures, found.trash);
        self.arrange(had);
    }

    // The thumbnails of the list shown, each with its file.
    fn had(&mut self) -> BTreeMap<File, Thumb> { let files = if self.in_trash { &self.trash } else { &self.pictures }; files.iter().cloned().zip(core::mem::take(&mut self.thumbs)).collect() }

    // The list shown put in its order, with the thumbnails there are, and what of it is where.
    fn arrange(&mut self, mut had: BTreeMap<File, Thumb>) {
        let order = self.order;
        for files in [&mut self.pictures, &mut self.trash] { files.sort_by(|a, b| order.compare(a, b)); }
        self.thumbs = self.files().iter().map(|file| had.remove(file).unwrap_or(Thumb::Missing)).collect();
        self.lay();
    }

    fn lay(&mut self) {
        self.layout = Layout::new(self.canvas.width, &album::groups(self.files(), self.order));
        self.chosen = self.chosen.min(self.files().len().saturating_sub(1));
        self.top = self.layout.reveal(self.chosen, self.top, self.page());
        self.told = false;
    }

    fn run(&mut self) {
        self.draw();
        loop {
            // A thumbnail at a time is made while nothing is asked for.
            let making = if self.view.is_none() && self.asked.is_none() && !self.making.busy() { self.missing() } else { None };
            if self.canvas.resized() { self.lay(); self.draw(); }
            let plays = self.on();
            let reads = self.making.busy() || self.view.as_ref().is_some_and(View::busy);
            // A video of the slide show plays to its end; a picture gives way to the next, whether it moves or not.
            let slide = self.slide.filter(|_| plays.is_none() || self.moves());
            let wait = if reads || making.is_some() { 0 } else { plays.unwrap_or(60_000).min(slide.map_or(60_000, |at| at.saturating_sub(now_ms()))) };
            match input(wait as usize) {
                Some(Input::Key(event)) => {
                    let Some(key) = Key::from_event(event.to_word()) else { continue };
                    if self.stop() { continue; }
                    self.said.clear();
                    let act = self.key(key);
                    if act != Some(Act::Throw) { self.sure = None; }
                    if act.is_some_and(|act| self.act(act)) { return; }
                    self.draw();
                }
                Some(Input::Pointer(pointer)) => { if self.pointer(pointer) { return; } }
                None => {
                    if let Some(index) = making { self.make(index); }
                    else if reads { self.wait(); }
                    else if slide.is_some_and(|at| now_ms() >= at) { self.next(1); self.slide(); self.draw(); }
                }
            }
        }
    }

    // What is being read is waited for a while, and shown once it is there.
    fn wait(&mut self) {
        if let Some((file, thumb)) = self.making.wait(TURN_MS) { if let Some(index) = self.files().iter().position(|one| *one == file) { self.made(index, thumb); } }
        let there = self.view.as_ref().is_some_and(View::there);
        if !self.view.as_mut().is_some_and(|view| view.wait(TURN_MS)) { return; }
        self.draw();
        if there { return; }
        self.shown();
        if self.slide.is_some() { self.slide(); } else if core::mem::take(&mut self.plays) { if let Some(film) = self.film() { film.play(); } }
    }

    // The slide show has a picture for a while, and a video while it plays.
    fn slide(&mut self) {
        let film = self.film().map(Film::play).is_some();
        self.slide = Some(now_ms() + if film { 0 } else { SLIDE_MS });
    }

    // The video or the moving picture goes on: its next picture, when it is due, and the line that says where it is. Returns when it goes
    // on next.
    fn on(&mut self) -> Option<u64> {
        let (area, asked) = (self.area(), self.asked.is_some());
        let view = self.view.as_mut().filter(|view| view.film.is_some() || view.moving.is_some())?;
        let went = view.wait_ms().is_some();
        if view.on() && !asked {
            let (x, y, w, h) = view.paint(&mut self.canvas, area);
            self.canvas.show(x, y, w, h);
        }
        let wait = view.wait_ms();
        if view.moving.is_some() {
            // Shown as often as it says, it stands at its last picture, and the line under it says so.
            if went && wait.is_none() { mind::println!("[GALLERY] ENDED"); if !asked { self.draw(); } }
            mind::windowed::flush();
            return wait;
        }
        let at = self.place();
        let was = core::mem::replace(&mut self.at, at);
        if at != was && !asked {
            // Come to its end it shows the sign to play it again.
            if at.0 != was.0 { self.draw(); } else if self.bars { self.foot(); self.canvas.show(0, area.1, self.canvas.width, self.canvas.height - area.1); }
        }
        mind::windowed::flush();
        wait
    }

    // Where the video is, as the line under it can show.
    fn place(&mut self) -> (bool, u64, usize) {
        let room = self.canvas.width.saturating_sub(16);
        self.film().map_or(Default::default(), |film| { let place = film.place(); (film.plays(), place / 1_000_000, (place as u128 * room as u128 / film.movie.length().max(1) as u128) as usize) })
    }

    // Goes to the place in the video that a pixel of its line stands for.
    fn seek(&mut self, x: usize) {
        let room = self.canvas.width.saturating_sub(16).max(1);
        if let Some(film) = self.film() { film.seek((film.movie.length() as u128 * x.saturating_sub(8).min(room) as u128 / room as u128) as u64); }
    }

    // The first thumbnail missing of the page shown, or else of the next one.
    fn missing(&self) -> Option<usize> {
        let page = self.page();
        [self.top, self.top + page].into_iter().find_map(|top| self.layout.shown(top, page).iter().flat_map(|row| row.first..row.first + row.count).find(|&index| matches!(self.thumbs[index], Thumb::Missing)))
    }

    fn make(&mut self, index: usize) {
        if self.thumbs.iter().filter(|thumb| matches!(thumb, Thumb::Ready { .. })).count() >= THUMBS {
            for far in 0..self.thumbs.len() { if far.abs_diff(index) > THUMBS / 3 && matches!(self.thumbs[far], Thumb::Ready { .. }) { self.thumbs[far] = Thumb::Missing; } }
        }
        if let Some(thumb) = self.making.get(if self.in_trash { &self.trash[index] } else { &self.pictures[index] }) { self.made(index, thumb); }
    }

    fn made(&mut self, index: usize, thumb: Thumb) {
        self.thumbs[index] = thumb;
        // The page is covered while a picture is shown alone or a name is asked for.
        let seen = self.view.is_none() && self.asked.is_none();
        let (top, page) = (self.top, self.page());
        if let Some((x, y)) = self.layout.place(index).filter(|_| seen) {
            if y + album::TILE.1 > top && y < top + page { self.tile(index); self.canvas.show(x.saturating_sub(4), 0, album::TILE.0 + 8, LINE + page); mind::windowed::flush(); }
        }
        if self.missing().is_none() && !core::mem::replace(&mut self.told, true) {
            mind::println!("[GALLERY] THUMBNAILS: {} MADE, {} KEPT FROM BEFORE, {} NOT TO BE READ", self.making.made, self.making.kept, self.making.bad);
        }
        if seen && index == self.chosen { self.foot(); self.canvas.show_all(); }
    }

    // Ends the slide show; false: there is none.
    fn stop(&mut self) -> bool {
        if self.slide.take().is_none() { return false; }
        (self.bars, self.said) = (true, String::from("the slide show is over"));
        self.draw();
        true
    }

    // The chosen picture is shown alone.
    fn open(&mut self) {
        let Some(file) = self.files().get(self.chosen).cloned() else { self.view = None; return };
        // The one shown goes first, and what is being read: both may not fit.
        self.view = None;
        self.making.stop();
        (self.sure, self.plays) = (None, false);
        self.view = Some(View::open(&file, self.area()));
        self.canvas.title(&format!("gallery {}", names::part(&file.path).1));
        self.draw();
        self.shown();
    }

    // It is said where the picture is, once it is there.
    fn shown(&self) {
        let Some(file) = self.files().get(self.chosen) else { return };
        if let Some(view) = self.view.as_ref().filter(|view| view.there()) {
            let (x, y, w, h) = view.look.part();
            mind::println!("[GALLERY] SHOWN {}: {} OF {}, {}x{} AT {},{}", file.path, self.chosen + 1, self.files().len(), w, h, x, y);
        }
    }

    // On by so many pictures, round the end.
    fn next(&mut self, by: isize) {
        let count = self.files().len() as isize;
        if count == 0 { return; }
        self.chosen = (self.chosen as isize + by).rem_euclid(count) as usize;
        self.open();
    }

    fn shut(&mut self) { self.view = None; self.single = false; self.slide = None; self.bars = true; self.canvas.title("gallery"); self.lay(); }

    fn key(&mut self, key: Key) -> Option<Act> {
        if let Some(line) = &mut self.asked {
            match line.key(key) {
                Edit::Submit => { let typed = String::from(line.as_str()); self.answered(Some(&typed)); }
                Edit::Cancel => self.answered(None),
                _ => {}
            }
            return None;
        }
        let (shown, film, moving) = (self.view.is_some(), self.view.is_some() && self.is_film(), self.moves());
        // What of a picture is larger than the frame is moved over it; a fitted one gives way to the next.
        let moves = self.view.as_ref().is_some_and(|view| view.look.moves());
        let arrow = |dx: isize, dy: isize| (dx * ARROW, dy * ARROW);
        let (step, act) = match key.code() {
            Code::Left => (Some((-1, 0)), if film { Act::Back } else { Act::Previous }), Code::Right => (Some((1, 0)), if film { Act::On } else { Act::Next }), Code::Up => (Some((0, -1)), Act::Previous), Code::Down => (Some((0, 1)), Act::Next),
            Code::Esc => (None, if shown && !self.single { Act::All } else { Act::Quit }),
            Code::Enter => (None, if shown { Act::Next } else { Act::Open }),
            Code::Delete => (None, Act::Throw),
            Code::F(2) => (None, Act::Rename),
            Code::Tab if shown => (None, Act::Bars),
            Code::PageDown if shown => (None, Act::Next), Code::PageUp | Code::Backspace if shown => (None, Act::Previous),
            Code::PageDown | Code::PageUp | Code::Home | Code::End if !shown => { self.go(key.code()); return None; }
            Code::Home if shown => { self.chosen = 0; self.open(); return None; }
            Code::End if shown => { self.chosen = self.files().len().saturating_sub(1); self.open(); return None; }
            Code::Char => (None, letter(key, shown, film, moving, self.in_trash)?),
            _ => return None,
        };
        let Some((dx, dy)) = step else { return Some(act) };
        match &mut self.view {
            Some(view) if moves => { let (dx, dy) = arrow(dx, dy); view.look.shift(dx, dy); None }
            Some(_) => Some(act),
            None => { self.go(key.code()); None }
        }
    }

    // Another picture of the grid is chosen.
    fn go(&mut self, code: Code) {
        let last = self.files().len().saturating_sub(1);
        let rows = (self.page() / (album::TILE.1 + album::GAP)).max(1) as isize;
        self.chosen = match code {
            Code::Left => self.chosen.saturating_sub(1), Code::Right => (self.chosen + 1).min(last),
            Code::Up => self.layout.step(self.chosen, -1), Code::Down => self.layout.step(self.chosen, 1),
            Code::PageUp => self.layout.step(self.chosen, -rows), Code::PageDown => self.layout.step(self.chosen, rows),
            Code::Home => 0, _ => last,
        };
        self.top = self.layout.reveal(self.chosen, self.top, self.page());
    }

    /// Does what is asked for; true: the program is closed.
    fn act(&mut self, act: Act) -> bool {
        match act {
            Act::Quit => return true,
            // One chosen in the grid plays at once; one come to from another waits.
            Act::Open => { self.open(); match self.film() { Some(film) => film.play(), None => self.plays = true } }
            Act::Previous => self.next(-1),
            Act::Next => self.next(1),
            Act::All => self.shut(),
            Act::Larger | Act::Smaller | Act::Fit | Act::Full => self.zoom(act, None),
            Act::Turn => if let Some(view) = &mut self.view { view.turned(); },
            Act::Bars => self.bars = !self.bars,
            Act::Slides => if !self.files().is_empty() { self.bars = false; self.open(); self.slide(); },
            Act::Play => match &mut self.view { Some(View { film: Some(film), .. }) => if film.plays() { film.pause(); } else { film.play(); }, Some(view) => view.play(), None => {} },
            Act::Back | Act::On => if let Some(film) = self.film() { film.skip(if act == Act::On { STEP } else { -STEP }); },
            Act::FrameBack | Act::FrameOn => {
                let by = if act == Act::FrameOn { 1 } else { -1 };
                match &mut self.view { Some(View { film: Some(film), .. }) => film.step(by), Some(view) => view.step(by), None => {} }
            }
            Act::Order => { let (path, had) = (self.path(), self.had()); self.order = self.order.next(); self.arrange(had); self.choose(path); self.said = String::from(self.order.name()); }
            Act::Again => { let path = self.path(); self.look(); self.choose(path); }
            Act::Trash => { self.in_trash = !self.in_trash; (self.chosen, self.top) = (0, 0); self.arrange(BTreeMap::new()); }
            Act::Rename => if let (Some(path), false) = (self.path(), self.in_trash) {
                if let Some(film) = self.film() { film.pause(); }
                let mut line = InputLine::new();
                let name = names::part(&path).1;
                line.set(names::split(name).map_or(name, |(stem, _)| stem));
                self.asked = Some(line);
                wants_text(true);
            },
            Act::Throw => self.throw(),
            Act::Restore => if let (Some(path), true) = (self.path(), self.in_trash) {
                self.let_go();
                match files::restore(&path) {
                    Ok(to) => { mind::println!("[GALLERY] PUT BACK: {}", to); self.said = format!("put back: {}", names::part(&to).1); self.moved(&path, Some(&to)); }
                    Err(why) => self.kept(format!("not put back: {}", why)),
                }
            },
        }
        false
    }

    fn path(&self) -> Option<String> { self.files().get(self.chosen).map(|file| file.path.clone()) }
    fn choose(&mut self, path: Option<String>) {
        self.chosen = path.and_then(|path| self.files().iter().position(|file| file.path == path)).unwrap_or(0);
        self.top = self.layout.reveal(self.chosen, self.top, self.page());
    }

    fn zoom(&mut self, act: Act, at: Option<(usize, usize)>) {
        let Some(view) = &mut self.view else { return };
        match act { Act::Larger => view.look.larger(at), Act::Smaller => view.look.smaller(at), Act::Full => view.look.set(Some(100), at), _ => view.look.set(None, None) }
        view.sharpen();
        let (total, from) = (view.look.total(), view.look.from());
        mind::println!("[GALLERY] AT {} %: {}x{} FROM {},{}", view.look.percent(), total.0, total.1, from.0, from.1);
    }

    // The chosen picture goes to the trash; from there for good, when it is asked for twice.
    fn throw(&mut self) {
        let Some(path) = self.path() else { return };
        let name = String::from(names::part(&path).1);
        if self.in_trash {
            if self.sure.take().as_ref() != Some(&path) { self.said = String::from("D once more removes it for good"); self.sure = Some(path); return; }
            self.let_go();
            match files::remove(&path) {
                Ok(()) => { mind::println!("[GALLERY] REMOVED: {}", path); self.said = String::from("removed"); self.moved(&path, None); }
                Err(why) => self.kept(format!("not removed: {}", why)),
            }
            return;
        }
        self.let_go();
        match files::throw(&path) {
            Ok(to) => { mind::println!("[GALLERY] TO THE TRASH: {}", to); self.said = format!("in the trash for {} days: {}", shelf::DAYS, name); self.moved(&path, Some(&to)); }
            Err(why) => self.kept(format!("not put into the trash: {}", why)),
        }
    }

    // The video's file is closed before it goes elsewhere.
    fn let_go(&mut self) { self.making.stop(); if let Some(view) = &mut self.view { view.let_go(); } }
    // It stayed where it was: it is opened again.
    fn kept(&mut self, said: String) { if self.view.is_some() && self.is_film() { self.open(); } self.said = said; }

    // The picture at `path`, the chosen one, is at `to` now, in the other list, or gone; the next one takes its place.
    fn moved(&mut self, path: &str, to: Option<&str>) {
        thumbs::forget(path);
        let (from, other) = if self.in_trash { (&mut self.trash, &mut self.pictures) } else { (&mut self.pictures, &mut self.trash) };
        from.retain(|file| file.path != path);
        if let Some(file) = to.and_then(|to| files::one(to).ok()) { other.push(file); let order = self.order; other.sort_by(|a, b| order.compare(a, b)); }
        if self.chosen < self.thumbs.len() { self.thumbs.remove(self.chosen); }
        let shown = self.view.is_some();
        self.lay();
        if shown && !self.files().is_empty() { let said = core::mem::take(&mut self.said); self.open(); self.said = said; } else if shown { self.shut(); }
    }

    // The new name typed, or none.
    fn answered(&mut self, typed: Option<&str>) {
        self.asked = None;
        wants_text(false);
        let (Some(typed), Some(path)) = (typed, self.path()) else { return };
        self.let_go();
        match files::rename(&path, typed).and_then(|to| files::one(&to)) {
            Ok(file) => {
                mind::println!("[GALLERY] RENAMED: {}", file.path);
                thumbs::forget(&path);
                self.said = format!("renamed: {}", names::part(&file.path).1);
                if let Some(view) = &mut self.view { view.renamed(&file); }
                let to = file.path.clone();
                let mut had = self.had();
                if let Some(thumb) = had.remove(&self.pictures[self.chosen]) { had.insert(file.clone(), thumb); }
                self.pictures[self.chosen] = file;
                self.arrange(had);
                self.choose(Some(to));
                let said = core::mem::take(&mut self.said);
                self.kept(said);
            }
            Err(why) => self.kept(format!("not renamed: {}", why)),
        }
    }

    // A pointer's event; true: the program is closed.
    fn pointer(&mut self, pointer: Pointer) -> bool {
        let at = self.canvas.at(&pointer);
        self.canvas.point();
        let page = self.page();
        if pointer.wheel != 0 || pointer.across != 0 {
            match &mut self.view {
                Some(_) if pointer.wheel != 0 => self.zoom(if pointer.wheel < 0 { Act::Larger } else { Act::Smaller }, Some(at)),
                Some(view) => view.look.shift(pointer.across as isize * ARROW, 0),
                None => self.scroll(pointer.wheel as isize * WHEEL),
            }
            self.draw();
        }
        let down = pointer.buttons & POINTER_LEFT != 0;
        if pointer.buttons & POINTER_RIGHT != 0 && self.view.is_none() && self.held.is_none() {
            if let Some(index) = self.under(at).filter(|&index| index != self.chosen) { self.chosen = index; self.said.clear(); self.draw(); }
        }
        match (&mut self.held, down) {
            (None, true) => self.held = Some(Held { from: at, last: at, moved: false }),
            (Some(held), true) => {
                let by = (held.last.0 as isize - at.0 as isize, held.last.1 as isize - at.1 as isize);
                held.moved |= held.from.0.abs_diff(at.0).max(held.from.1.abs_diff(at.1)) > SLIP;
                if !held.moved || by == (0, 0) { return false; }
                held.last = at;
                let held_from = held.from;
                if self.view.is_some() && self.is_film() && self.bars && held_from.1 >= self.area().1 { return false; }
                match &mut self.view { Some(view) if view.look.moves() => view.look.shift(by.0, by.1), Some(_) => return false, None => { if self.top == self.layout.clamp(self.top.saturating_add_signed(by.1), page) { return false; } self.scroll(by.1); } }
                self.draw();
            }
            (Some(_), false) => {
                let Some(held) = self.held.take() else { return false };
                return self.released(held, at);
            }
            (None, false) => {}
        }
        false
    }

    fn scroll(&mut self, by: isize) { self.top = self.layout.clamp(self.top.saturating_add_signed(by), self.page()); }

    // The picture of the grid under a pixel.
    fn under(&self, (x, y): (usize, usize)) -> Option<usize> { let y = y.checked_sub(LINE)?; if y < self.page() { self.layout.at(x, self.top + y) } else { None } }

    // The button of the pointer came up: a press where it went down, or a swipe.
    fn released(&mut self, held: Held, at: (usize, usize)) -> bool {
        self.said.clear();
        if self.stop() { return false; }
        // A button under the line asked for, or it is left.
        if self.asked.is_some() {
            if held.moved { return false; }
            if let Some(key) = self.foot.answer(at.0 / 8, at.1 / 16) { self.key(key); } else { self.answered(None); }
            self.draw();
            return false;
        }
        // Its line: where the button comes up is where the video goes on.
        let line = self.area().1;
        if self.view.is_some() && self.is_film() && self.bars && (line..line + PLACE).contains(&held.from.1) { self.seek(at.0); self.draw(); return false; }
        if held.moved {
            let (dx, dy) = (at.0 as isize - held.from.0 as isize, at.1 as isize - held.from.1 as isize);
            if self.view.as_ref().is_some_and(|view| !view.look.moves()) && dx.abs() >= SWIPE && dx.abs() > 2 * dy.abs() { self.next(if dx < 0 { 1 } else { -1 }); self.draw(); }
            return false;
        }
        let foot = !self.bars || self.view.is_none() || at.1 >= self.area().1;
        let act = match (if foot && self.bars { self.canvas.button(self.buttons(), at) } else { None }, &self.view) {
            (Some(act), _) => Some(act),
            (None, None) => { if let Some(index) = self.under(at) { self.chosen = index; Some(Act::Open) } else { None } }
            (None, Some(_)) if self.bars && at.1 >= self.area().1 => None,
            (None, Some(_)) => Some(match at.0 * 4 / self.canvas.width { 0 => Act::Previous, 3.. => Act::Next, _ if self.is_film() => Act::Play, _ => Act::Bars }),
        };
        if act != Some(Act::Throw) { self.sure = None; }
        if act.is_some_and(|act| self.act(act)) { return true; }
        self.draw();
        false
    }

    fn draw(&mut self) {
        match self.view.is_some() { true => self.draw_view(), false => self.draw_grid() }
        if let Some(line) = &mut self.asked { self.foot = self.canvas.dialog(|grid| { let width = grid.cols.min(56); input_dialog(grid, " A new name ", "Enter gives it, Esc leaves the old one", line, width, &DARK) }).1; }
        self.canvas.show_all();
    }

    fn draw_view(&mut self) {
        let area = self.area();
        let Some(view) = &mut self.view else { return };
        view.draw(&mut self.canvas, area);
        if self.bars { self.foot(); }
        else if !self.said.is_empty() { let (width, y) = (self.canvas.width, self.canvas.height.saturating_sub(TEXT_LINE)); self.canvas.screen().fill(0, y, width, TEXT_LINE, BAR); let said = self.said.clone(); self.canvas.text(8, y + 2, width - 16, &said, TEXT); }
    }

    fn draw_grid(&mut self) {
        let (width, page) = (self.canvas.width, self.page());
        self.canvas.screen().fill(0, LINE, width, page, GROUND);
        let rows: Vec<album::Row> = self.layout.shown(self.top, page).to_vec();
        for row in rows {
            if row.count == 0 {
                if let (Some(file), Some(y)) = (self.files().get(row.first), (LINE + row.y + 10).checked_sub(self.top)) { let text = self.order.heading(file); let left = self.layout.left; self.canvas.text(left, y, width - left, &text, BRIGHT); }
            } else { for index in row.first..row.first + row.count { self.tile(index); } }
        }
        if self.files().is_empty() {
            let text = if self.in_trash { String::from("the trash is empty") } else { format!("no pictures and no videos in {}", self.places()) };
            let left = width.saturating_sub(text.chars().count() * 8) / 2;
            self.canvas.text(left, LINE + page / 2, width - left, &text, DIM);
        }
        // Over what of the first row was drawn above the page.
        self.canvas.screen().fill(0, 0, width, LINE, BAR);
        let title = if self.in_trash { format!("The trash: {}", count(&self.trash)) } else { format!("{}, {}", count(&self.pictures), self.order.name()) };
        self.canvas.text(8, 8, width - 16, &title, TEXT);
        self.foot();
    }

    // A picture's tile: its thumbnail in the middle, a frame round the chosen one.
    fn tile(&mut self, index: usize) {
        let Some((x, y)) = self.layout.place(index) else { return };
        let (page, (w, h)) = (self.page(), album::TILE);
        // Only the lines in the page are drawn: `line` gives where one of the tile is in the frame.
        let (top, width) = (self.top, self.canvas.width);
        let line = |row: usize| (y + row).checked_sub(top).filter(|&at| at < page).map(|at| LINE + at);
        let screen = self.canvas.screen();
        let frame = if index == self.chosen { BRIGHT } else { GROUND };
        for row in 0..h { if let Some(at) = line(row) { screen.fill(x, at, w, 1, if row < 2 || row >= h - 2 { frame } else { BAR }); screen.fill(x, at, 2, 1, frame); screen.fill(x + w - 2, at, 2, 1, frame); } }
        match &self.thumbs[index] {
            Thumb::Missing => {}
            Thumb::Ready { size, dots, of } => {
                let length = (of.ms > 0).then(|| format!("► {}", clock(of.ms.max(1000) as u64 * 1000)));
                let (left, down, pixels) = (x + (w - size.0) / 2, (h - size.1) / 2, self.canvas.pixels());
                for (row, dots) in dots.chunks(size.0).enumerate() { if let Some(at) = line(down + row) { let from = at * width + left; let to = (from + size.0).min((at + 1) * width); if from < to { pixels[from..to].copy_from_slice(&dots[..to - from]); } } }
                if let Some(length) = length {
                    let row = h - 4 - 18;
                    if (0..18).all(|down| line(row + down).is_some()) { if let Some(at) = line(row) { let cells = length.chars().count() * 8; screen.fill(x + 4, at, cells + 8, 18, GROUND); screen.text16(x + 8, at + 1, &length, TEXT, None); } }
                }
            }
            Thumb::Bad(_) => if (0..16).all(|row| line(h / 2 - 8 + row).is_some()) { if let Some(at) = line(h / 2 - 8) { screen.text16(x + (w - 12 * 8) / 2, at, "not readable", DIM, None); } },
        }
    }

    // The line of what is chosen or was said, and the buttons.
    fn foot(&mut self) {
        let buttons = self.buttons();
        let top = self.canvas.height.saturating_sub(foot(buttons, self.canvas.width) + TEXT_LINE);
        let width = self.canvas.width;
        self.at = self.place();
        if self.view.is_some() && self.is_film() {
            let (y, at, screen) = (top.saturating_sub(PLACE), self.at.2, self.canvas.screen());
            screen.fill(0, y, width, PLACE, BAR);
            screen.fill(8, y + PLACE / 2 - 1, width - 16, 3, DIM);
            screen.fill(8, y + PLACE / 2 - 1, at, 3, BRIGHT);
            screen.fill((8 + at).saturating_sub(3), y + 3, 7, PLACE - 5, TEXT);
        }
        self.canvas.screen().fill(0, top, width, TEXT_LINE, BAR);
        let text = match (&self.view, self.files().get(self.chosen)) {
            _ if !self.said.is_empty() => self.said.clone(),
            (Some(view), _) => format!("{}/{}   {}", self.chosen + 1, self.files().len(), view.about()),
            (None, Some(file)) => {
                let (_, _, _, hour, minute, _) = mind::fs::fat_time(file.modified);
                let mut name = names::part(&file.path).1;
                let mut text = match self.thumbs.get(self.chosen) { Some(Thumb::Ready { of, .. }) => format!("{}×{}   {}", of.size.0, of.size.1, if of.ms > 0 { format!("{}   ", clock(of.ms.max(1000) as u64 * 1000)) } else { String::new() }), Some(Thumb::Bad(why)) => format!("{}   ", why), _ => String::new() };
                text += &format!("{} KB   {} {:02}:{:02}", file.size.div_ceil(1024), album::day(file.modified), hour, minute);
                if self.in_trash { if let Some(days) = files::days(name) { text += &format!("   {} days left", days); } if let Some((_, was)) = shelf::whence(name) { name = was; } }
                format!("{}   {}", name, text)
            }
            _ => String::new(),
        };
        self.canvas.text(8, top + 2, width - 16, &text, TEXT);
        self.canvas.buttons(buttons);
    }
}

// `2 pictures and 1 video`: what there is of them.
fn count(files: &[File]) -> String {
    let videos = files.iter().filter(|file| names::is_video(&file.path)).count();
    let one = |n: usize, word: &str| format!("{} {}{}", n, word, if n == 1 { "" } else { "s" });
    match (files.len() - videos, videos) { (pictures, 0) => one(pictures, "picture"), (0, videos) => one(videos, "video"), (pictures, videos) => format!("{} and {}", one(pictures, "picture"), one(videos, "video")) }
}

fn wants_text(on: bool) { if let Some(surface) = mind::windowed::surface() { surface.set_wants_text(on); } }

// What a letter asks for, in either layout, while a picture is shown or the grid is, of the pictures or the trash.
fn letter(key: Key, shown: bool, film: bool, moving: bool, in_trash: bool) -> Option<Act> {
    let act = match key.latin()?.to_ascii_uppercase() {
        'Q' => Act::Quit, 'D' => Act::Throw, 'U' => Act::Restore, 'S' => Act::Slides,
        ' ' if film => Act::Play, 'P' if moving => Act::Play, ',' if film || moving => Act::FrameBack, '.' if film || moving => Act::FrameOn,
        ' ' if shown => Act::Next, ' ' => Act::Open,
        '+' | '=' => Act::Larger, '-' => Act::Smaller, '0' => Act::Fit, '1' => Act::Full,
        'R' if shown => Act::Turn, 'G' if shown => Act::All,
        'R' => Act::Again, 'O' if !shown => Act::Order, 'T' if !shown => Act::Trash,
        'N' if !in_trash => Act::Rename,
        _ => return None,
    };
    let own = match act { Act::Restore => in_trash, Act::Slides => !in_trash || shown, Act::Larger | Act::Smaller | Act::Fit | Act::Full => shown, _ => true };
    own.then_some(act)
}

// The next key or pointer event; None after `ms` without one, or when the window has another size.
fn input(ms: usize) -> Option<Input> {
    let until = now_ms() + ms as u64;
    loop {
        if let Some(input) = mind::input::read_input() { return Some(input); }
        let now = now_ms();
        if mind::windowed::resize_pending() || now >= until { return None; }
        mind::time::sleep((until - now) as usize);
    }
}
