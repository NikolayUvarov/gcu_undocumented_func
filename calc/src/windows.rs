//! Charts in windows beside the sheet's (259-APP-0300): each is drawn again when its cells, the chart or the window's size
//! change, and says what the pointer is over. In the console there are none: a chart is lines of text there.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use calc::chart::{Chart, Data};
use calc::plot::{draw, Canvas};
use calc::screen::Screen;
use mind::abi::{event_key, pointer_absolute_fields, KEY_POINTER, SLOT_WINDOW};
use mind::input::{Code, Key};
use mind::ipc::Endpoint;
use mind::time::monotonic_ns;
use mind::window::{fit_pixels, Kind, STATE_HIDDEN};
use mind::windowed::Window;

// The slot a window's memory comes through, free again at once: the one the program's own window uses.
const RECEIVE: usize = 21;
const MOST: usize = 6;

struct Shown { chart: u32, window: Window, size: (usize, usize), room: (usize, usize), title: String, data: Option<(u64, Data)>, pointer: Option<(usize, usize)>, /** What is in the window is not what it should be. */ stale: bool, pixels: Vec<u32> }

pub struct Windows { open: Vec<Shown>, screen: (usize, usize), /** When one of them last heard something. */ heard: u64 }

fn title(chart: &Chart) -> String { format!("{} — calc", chart.called()) }

impl Windows {
    pub fn new(screen: (usize, usize)) -> Self { Self { open: Vec::new(), screen, heard: 0 } }
    pub fn is_empty(&self) -> bool { self.open.is_empty() }

    /// A window for a chart, or the one it has; false: there can be none.
    pub fn show(&mut self, id: u32, screen: &Screen) -> bool {
        if !mind::windowed::active() { return false; }
        if self.open.iter().any(|shown| shown.chart == id) { return true; }
        let Some((_, chart)) = screen.work.book.chart(id) else { return false };
        if self.open.len() == MOST { self.open.remove(0); }
        // As the file has it over the sheet, large enough to be read.
        let (wide, high) = chart.place.size;
        let width = (self.screen.0 * 9 / 20).clamp(480, 960).min(self.screen.0.max(1));
        let share = if wide > 0.0 && high > 0.0 { (high / wide).clamp(0.4, 1.2) } else { 0.56 };
        let size = fit_pixels(width, ((width as f64 * share) as usize).min(self.screen.1 * 4 / 5).max(200));
        let room = fit_pixels(self.screen.0.max(size.0), self.screen.1.max(size.1));
        let room = (room.0.max(size.0), room.1.max(size.1));
        let title = title(chart);
        let open = |room| Window::open(Endpoint(SLOT_WINDOW), RECEIVE, Kind::Pixels, room, size, &title).map(|window| (window, room));
        let Some((window, room)) = open(room).or_else(|| open(size)) else { mind::println!("[CALC] NO WINDOW FOR A CHART"); return false };
        mind::println!("[CALC] CHART {} IN WINDOW {}: {}X{} WITH ROOM FOR {}X{}", chart.name, window.id(), size.0, size.1, room.0, room.1);
        self.open.push(Shown { chart: id, window, size, room, title, data: None, pointer: None, stale: true, pixels: Vec::new() });
        self.heard = monotonic_ns();
        true
    }

    /// Takes what the windows were given, and draws those that are stale.
    pub fn turn(&mut self, screen: &Screen) {
        let mut heard = false;
        self.open.retain_mut(|shown| {
            let Some((_, chart)) = screen.work.book.chart(shown.chart) else { return false };
            let surface = shown.window.surface();
            while let Some(word) = shown.window.event() {
                heard = true;
                if event_key(word) == KEY_POINTER {
                    if let Some((_, x, y, _)) = pointer_absolute_fields(word) { if shown.pointer != Some((x, y)) { shown.pointer = Some((x, y)); shown.stale = true; } }
                    continue;
                }
                if Key::from_event(word).is_some_and(|key| key.code() == Code::Esc) { return false; }
            }
            if shown.window.closed() { return false; }
            if let Some((width, height)) = surface.wanted() {
                let size = (width.clamp(1, shown.room.0), height.clamp(1, shown.room.1));
                if size != shown.size && surface.set_size(size.0, size.1) { shown.size = size; shown.stale = true; shown.pointer = None; heard = true; mind::println!("[CALC] CHART {} IS {}X{}", chart.name, size.0, size.1); }
            }
            if shown.data.as_ref().is_none_or(|(version, _)| *version != screen.work.version) {
                shown.data = Some((screen.work.version, Data::of(chart, &screen.work.book)));
                let title = title(chart);
                if title != shown.title { surface.set_title(&title); shown.title = title; }
                shown.stale = true;
            }
            if shown.stale && surface.state() != STATE_HIDDEN {
                let ((width, height), Some((_, data))) = (shown.size, &shown.data) else { return true };
                shown.pixels.resize(width * height, 0);
                draw(&mut Canvas::new(&mut shown.pixels, width, height, width), chart, data, shown.pointer);
                // Safe: the window has room for its size, and only the manager reads it.
                unsafe { core::ptr::copy_nonoverlapping(shown.pixels.as_ptr(), surface.content().cast::<u32>(), width * height); }
                surface.changed(None);
                shown.stale = false;
            }
            true
        });
        if heard { self.heard = monotonic_ns(); }
    }

    /// How long to sleep: they have no waker, so one that is used is looked at often.
    pub fn pause(&self) -> usize { if monotonic_ns().saturating_sub(self.heard) < 3_000_000_000 { 20 } else { 100 } }
}
