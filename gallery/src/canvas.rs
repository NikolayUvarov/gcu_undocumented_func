//! gallery's screen (267-APP-0281), and camera's through `#[path]` (267-APP-0282): a frame of pixels drawn whole in memory and then put on the program's screen, or into
//! its window in `wm`, so that nothing flickers; bars of buttons, dialogs of cells, and on a screen the pointer.
use crate::buttons::{self, Buttons};
use alloc::vec;
use alloc::vec::Vec;
use core::ops::{Deref, DerefMut};
use mind::abi::BootInfo;
use mind::gfx::Screen;
use mind::tui::{Cell, Grid, Style};

/// The colours: the ground, a bar's, a button's, and the texts'.
pub const GROUND: u32 = 0x10_1820;
pub const BAR: u32 = 0x1C_2834;
pub const BUTTON: u32 = 0x2C_3E50;
pub const TEXT: u32 = 0xD0_D0D0;
pub const DIM: u32 = 0x80_90A0;
pub const BRIGHT: u32 = 0x80_D0FF;
/// The height of a line of buttons, tall enough for a finger, and of a line of text.
pub const LINE: usize = 32;
pub const TEXT_LINE: usize = 20;

/// The pointer on a screen of its own: a row's bits from the left, its edge and its inside.
const ARROW: [(u16, u16); 16] = [
    (0x8000, 0), (0xC000, 0), (0xA000, 0x4000), (0x9000, 0x6000), (0x8800, 0x7000), (0x8400, 0x7800), (0x8200, 0x7C00), (0x8100, 0x7E00),
    (0x8080, 0x7F00), (0x87C0, 0x7800), (0x9400, 0x6800), (0xB400, 0x4800), (0xCA00, 0x0400), (0x0A00, 0x0400), (0x0500, 0x0200), (0x0600, 0)];
const ARROW_WIDTH: usize = 12;

// A cell a dialog did not draw.
const CLEAR: Cell = Cell { ch: '\u{FFFF}', style: Style { fg: 0, bg: 0 } };

/// What is drawn into: dots in memory, the program's own or lent to it.
pub struct Frame { dots: *mut u32, pub width: usize, pub height: usize, _own: Vec<u32> }

pub struct Canvas { pub frame: Frame, fb: *mut u32, stride: usize, windowed: bool, arrow: Option<(usize, usize)> }
impl Deref for Canvas { type Target = Frame; fn deref(&self) -> &Frame { &self.frame } }
impl DerefMut for Canvas { fn deref_mut(&mut self) -> &mut Frame { &mut self.frame } }

impl Canvas {
    /// The program's screen, or its window, which asks for `size`.
    pub fn open(boot: &'static BootInfo, size: (usize, usize), title: &str) -> Option<Self> {
        let info = mind::windowed::pixels(boot, size.0, size.1, title);
        if info.fb_ptr.is_null() { return None; }
        let windowed = mind::windowed::active();
        if !windowed { mind::input::pointer_area((info.width, info.height), 0, 0, info.width, info.height); }
        mind::input::pointer(true);
        Some(Self { frame: Frame::new(info.width, info.height), fb: info.fb_ptr, stride: info.stride, windowed, arrow: None })
    }

    /// Takes the size the window's manager asked for; whether everything is to be drawn again.
    pub fn resized(&mut self) -> bool {
        let Some(info) = mind::windowed::pixels_resized() else { return false };
        (self.fb, self.stride, self.frame) = (info.fb_ptr, info.stride, Frame::new(info.width, info.height));
        true
    }

    /// The title of the window.
    pub fn title(&self, title: &str) { if let Some(surface) = mind::windowed::surface() { surface.set_title(title); } }

    /// The screen itself: what is drawn there is gone when that part of the frame is shown.
    pub fn glass(&self) -> Screen { unsafe { Screen::at(self.fb, self.width, self.height, self.stride) } }

    /// Puts a part of the frame on the screen.
    pub fn show(&mut self, x: usize, y: usize, w: usize, h: usize) {
        let (right, bottom) = ((x + w).min(self.width), (y + h).min(self.height));
        if x >= right { return; }
        for y in y..bottom { unsafe { core::ptr::copy_nonoverlapping(self.dots.add(y * self.width + x), self.fb.add(y * self.stride + x), right - x) } }
        if let Some(at) = self.arrow { if at.0 < right && at.0 + ARROW_WIDTH > x && at.1 < bottom && at.1 + ARROW.len() > y { self.draw_arrow(at); } }
    }
    pub fn show_all(&mut self) { self.show(0, 0, self.width, self.height); }

    fn draw_arrow(&self, (x, y): (usize, usize)) {
        let screen = self.glass();
        for (row, (edge, inside)) in ARROW.into_iter().enumerate() {
            for column in 0..ARROW_WIDTH {
                let bit = 0x8000 >> column;
                if edge & bit != 0 { screen.pixel(x + column, y + row, 0); } else if inside & bit != 0 { screen.pixel(x + column, y + row, 0xFF_FFFF); }
            }
        }
    }

    /// The pointer moved; `wm` draws one itself.
    pub fn point(&mut self) {
        if self.windowed { return; }
        let at = mind::input::pointer_pixel();
        if let Some((x, y)) = core::mem::replace(&mut self.arrow, at) { self.show(x, y, ARROW_WIDTH, ARROW.len()); }
        if let Some(at) = at { self.draw_arrow(at); }
    }

    /// The pixel a pointer's event is at.
    pub fn at(&self, pointer: &mind::input::Pointer) -> (usize, usize) { if self.windowed { (pointer.x, pointer.y) } else { mind::input::pointer_pixel().unwrap_or((pointer.x, pointer.y)) } }
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Self { let mut own = vec![GROUND; width * height]; Self { dots: own.as_mut_ptr(), width, height, _own: own } }
    /// One of `width` × `height` dots from `dots` on, which stay there and are nobody else's to hold for as long as it lives.
    #[allow(dead_code)]
    pub unsafe fn at(dots: *mut u32, width: usize, height: usize) -> Self { Self { dots, width, height, _own: Vec::new() } }

    pub fn screen(&mut self) -> Screen { unsafe { Screen::at(self.dots, self.width, self.height, self.width) } }
    pub fn pixels(&mut self) -> &mut [u32] { unsafe { core::slice::from_raw_parts_mut(self.dots, self.width * self.height) } }

    /// A text no wider than `width` pixels, its end left out when it is; returns the pixels it took.
    pub fn text(&mut self, x: usize, y: usize, width: usize, text: &str, colour: u32) -> usize {
        let (cells, count) = (width / 8, text.chars().count());
        let screen = self.screen();
        if count <= cells { return screen.text16(x, y, text, colour, None) * 8; }
        let end = text.char_indices().nth(cells.saturating_sub(1)).map_or(text.len(), |(at, _)| at);
        let drawn = screen.text16(x, y, &text[..end], colour, None);
        if cells > 0 { screen.glyph16(x + drawn * 8, y, '…', colour, None); }
        cells * 8
    }

    /// The buttons at the foot of the frame, over as many lines as they need.
    pub fn buttons<A: Copy>(&mut self, buttons: Buttons<A>) {
        let cols = self.width / 8;
        let top = self.height.saturating_sub(foot(buttons, self.width));
        let screen = self.screen();
        screen.fill(0, top, self.width, self.height - top, BAR);
        for (x, line, text, _) in buttons::place(buttons, cols) {
            let y = top + line * LINE;
            screen.fill(x * 8 - 6, y + 3, text.chars().count() * 8 + 12, LINE - 6, BUTTON);
            screen.text16(x * 8, y + (LINE - 16) / 2, text, TEXT, None);
        }
    }

    /// The button at a pixel.
    pub fn button<A: Copy>(&self, buttons: Buttons<A>, (x, y): (usize, usize)) -> Option<A> {
        let line = y.checked_sub(self.height.saturating_sub(foot(buttons, self.width)))? / LINE;
        // Half of the space between two buttons belongs to each.
        let near = |x: usize| buttons::at(buttons, self.width / 8, x, line);
        near(x / 8).or_else(|| near(x / 8 + 1)).or_else(|| near((x / 8).checked_sub(1)?))
    }

    /// A dialog of `mind::tui` over the frame, in cells of the font.
    pub fn dialog<T>(&mut self, draw: impl FnOnce(&mut Grid) -> T) -> T {
        let (cols, rows) = (self.width / 8, self.height / 16);
        let mut cells = vec![CLEAR; cols * rows];
        let mut grid = Grid::new(&mut cells, cols, rows);
        let result = draw(&mut grid);
        let screen = self.screen();
        for (at, cell) in cells.iter().enumerate().filter(|(_, cell)| cell.ch != CLEAR.ch) { screen.glyph16(at % cols * 8, at / cols * 16, cell.ch, cell.style.fg, Some(cell.style.bg)); }
        result
    }
}

/// The height the buttons take in a frame so wide.
pub fn foot<A: Copy>(buttons: Buttons<A>, width: usize) -> usize { buttons::lines(buttons, width / 8) * LINE }
