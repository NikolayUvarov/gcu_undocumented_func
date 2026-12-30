//! `mind:ui@1.0` bounded 2D RGBA/`0x00RRGGBB` framebuffer canvas, built-in 8x8 bitmap glyph rasterizer,
//! binary PPM (`P6`) serializer, `80x24` TUI text renderer, and bounded input event queue.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const MAX_UI_WIDTH: u32 = 1024;
pub const MAX_UI_HEIGHT: u32 = 768;
pub const MAX_UI_EVENTS: usize = 256;

pub const UI_EVENT_NONE: u32 = 0;
pub const UI_EVENT_KEY_DOWN: u32 = 1;
pub const UI_EVENT_KEY_UP: u32 = 2;
pub const UI_EVENT_CLOSE: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiEvent {
    pub kind: u32,
    pub code: u32,
}

impl UiEvent {
    pub const fn pack(self) -> u64 {
        ((self.kind as u64) << 32) | (self.code as u64)
    }
}

#[derive(Clone, Debug)]
pub struct UiCanvas {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
    pub presents: u32,
    pub text_draws: Vec<(i32, i32, String)>,
    pub events: VecDeque<UiEvent>,
}

impl UiCanvas {
    pub fn new(title: String, width: u32, height: u32) -> Option<Self> {
        if width == 0 || height == 0 || width > MAX_UI_WIDTH || height > MAX_UI_HEIGHT {
            return None;
        }
        let count = (width as usize).checked_mul(height as usize)?;
        Some(Self {
            title,
            width,
            height,
            pixels: vec![0u32; count],
            presents: 0,
            text_draws: Vec::new(),
            events: VecDeque::new(),
        })
    }

    pub fn clear(&mut self, rgb: u32) {
        let color = rgb & 0x00ff_ffff;
        self.pixels.fill(color);
        self.text_draws.clear();
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let color = rgb & 0x00ff_ffff;
        let x0 = x.max(0) as u32;
        let y0 = y.max(0) as u32;
        let x1 = (x.saturating_add(w)).max(0) as u32;
        let y1 = (y.saturating_add(h)).max(0) as u32;
        let x_end = x1.min(self.width);
        let y_end = y1.min(self.height);
        for py in y0..y_end {
            let row_start = (py * self.width) as usize;
            for px in x0..x_end {
                self.pixels[row_start + (px as usize)] = color;
            }
        }
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, rgb: u32) {
        let color = rgb & 0x00ff_ffff;
        if self.text_draws.len() < 128 {
            self.text_draws.push((x, y, String::from(text)));
        }
        let mut cx = x;
        for ch in text.chars() {
            if ch == '\n' {
                break;
            }
            let glyph = glyph_8x8(ch);
            for (row_idx, &row_bits) in glyph.iter().enumerate() {
                let py = y.saturating_add(row_idx as i32);
                if py < 0 || (py as u32) >= self.height {
                    continue;
                }
                for col_idx in 0..8 {
                    if ((row_bits >> (7 - col_idx)) & 1) != 0 {
                        let px = cx.saturating_add(col_idx);
                        if px >= 0 && (px as u32) < self.width {
                            let idx = (py as u32 * self.width + px as u32) as usize;
                            self.pixels[idx] = color;
                        }
                    }
                }
            }
            cx = cx.saturating_add(8);
        }
    }

    pub fn present(&mut self) {
        self.presents = self.presents.saturating_add(1);
    }

    pub fn push_event(&mut self, ev: UiEvent) -> bool {
        if self.events.len() >= MAX_UI_EVENTS {
            return false;
        }
        self.events.push_back(ev);
        true
    }

    pub fn poll_event(&mut self) -> u64 {
        self.events.pop_front().map_or(0, UiEvent::pack)
    }

    /// Serializes the 2D framebuffer into a binary Netpbm `P6` (`RGB24`) image.
    pub fn to_ppm(&self) -> Vec<u8> {
        let header = format!("P6\n{} {}\n255\n", self.width, self.height);
        let mut out = Vec::with_capacity(header.len() + self.pixels.len() * 3);
        out.extend_from_slice(header.as_bytes());
        for &px in &self.pixels {
            out.push(((px >> 16) & 0xff) as u8);
            out.push(((px >> 8) & 0xff) as u8);
            out.push((px & 0xff) as u8);
        }
        out
    }

    /// Renders a portable `76x20` bordered ASCII/UTF-8 TUI snapshot of the window.
    pub fn to_tui_string(&self) -> String {
        const COLS: usize = 74;
        const ROWS: usize = 16;
        let mut grid = vec![vec![b' '; COLS]; ROWS];
        for (px, py, text) in &self.text_draws {
            let col = ((*px).max(0) as usize * COLS) / (self.width.max(1) as usize);
            let row = ((*py).max(0) as usize * ROWS) / (self.height.max(1) as usize);
            if row < ROWS {
                for (i, b) in text.bytes().enumerate() {
                    if col + i < COLS && (0x20..=0x7e).contains(&b) {
                        grid[row][col + i] = b;
                    }
                }
            }
        }
        let mut out = String::new();
        out.push_str(&format!(
            "+-- [ {} ({}x{}, frame {}) ] ",
            self.title, self.width, self.height, self.presents
        ));
        while out.len() < COLS + 1 {
            out.push('-');
        }
        out.push_str("+\n");
        for row in grid {
            out.push('|');
            for b in row {
                out.push(b as char);
            }
            out.push_str("|\n");
        }
        out.push('+');
        for _ in 0..COLS {
            out.push('-');
        }
        out.push_str("+\n");
        out
    }
}

/// First-party procedural/compact 8x8 ASCII glyph patterns for legible PPM framebuffer rendering (`0x20..=0x7e`).
fn glyph_8x8(ch: char) -> [u8; 8] {
    match ch {
        ' ' => [0, 0, 0, 0, 0, 0, 0, 0],
        '!' => [0x18, 0x18, 0x18, 0x18, 0x18, 0x00, 0x18, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x7e, 0x00, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        ':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        '=' => [0x00, 0x00, 0x7e, 0x00, 0x7e, 0x00, 0x00, 0x00],
        '/' => [0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7e, 0x00],
        '0' => [0x3c, 0x66, 0x6e, 0x76, 0x66, 0x66, 0x3c, 0x00],
        '1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7e, 0x00],
        '2' => [0x3c, 0x66, 0x06, 0x1c, 0x30, 0x60, 0x7e, 0x00],
        '3' => [0x3c, 0x66, 0x06, 0x1c, 0x06, 0x66, 0x3c, 0x00],
        '4' => [0x0c, 0x1c, 0x3c, 0x6c, 0x7e, 0x0c, 0x0c, 0x00],
        '5' => [0x7e, 0x60, 0x7c, 0x06, 0x06, 0x66, 0x3c, 0x00],
        '6' => [0x1c, 0x30, 0x60, 0x7c, 0x66, 0x66, 0x3c, 0x00],
        '7' => [0x7e, 0x06, 0x0c, 0x18, 0x30, 0x30, 0x30, 0x00],
        '8' => [0x3c, 0x66, 0x66, 0x3c, 0x66, 0x66, 0x3c, 0x00],
        '9' => [0x3c, 0x66, 0x66, 0x3e, 0x06, 0x0c, 0x38, 0x00],
        'A' | 'a' => [0x3c, 0x66, 0x66, 0x7e, 0x66, 0x66, 0x66, 0x00],
        'B' | 'b' => [0x7c, 0x66, 0x66, 0x7c, 0x66, 0x66, 0x7c, 0x00],
        'C' | 'c' => [0x3c, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3c, 0x00],
        'D' | 'd' => [0x78, 0x6c, 0x66, 0x66, 0x66, 0x6c, 0x78, 0x00],
        'E' | 'e' => [0x7e, 0x60, 0x60, 0x7c, 0x60, 0x60, 0x7e, 0x00],
        'F' | 'f' => [0x7e, 0x60, 0x60, 0x7c, 0x60, 0x60, 0x60, 0x00],
        'G' | 'g' => [0x3c, 0x66, 0x60, 0x6e, 0x66, 0x66, 0x3e, 0x00],
        'H' | 'h' => [0x66, 0x66, 0x66, 0x7e, 0x66, 0x66, 0x66, 0x00],
        'I' | 'i' => [0x3c, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3c, 0x00],
        'J' | 'j' => [0x1e, 0x0c, 0x0c, 0x0c, 0x6c, 0x6c, 0x38, 0x00],
        'K' | 'k' => [0x66, 0x6c, 0x78, 0x70, 0x78, 0x6c, 0x66, 0x00],
        'L' | 'l' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7e, 0x00],
        'M' | 'm' => [0x63, 0x77, 0x7f, 0x6b, 0x63, 0x63, 0x63, 0x00],
        'N' | 'n' => [0x66, 0x76, 0x7e, 0x7e, 0x6e, 0x66, 0x66, 0x00],
        'O' | 'o' => [0x3c, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x00],
        'P' | 'p' => [0x7c, 0x66, 0x66, 0x7c, 0x60, 0x60, 0x60, 0x00],
        'Q' | 'q' => [0x3c, 0x66, 0x66, 0x66, 0x6a, 0x6c, 0x36, 0x00],
        'R' | 'r' => [0x7c, 0x66, 0x66, 0x7c, 0x6c, 0x66, 0x66, 0x00],
        'S' | 's' => [0x3c, 0x66, 0x60, 0x3c, 0x06, 0x66, 0x3c, 0x00],
        'T' | 't' => [0x7e, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        'U' | 'u' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x00],
        'V' | 'v' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3c, 0x18, 0x00],
        'W' | 'w' => [0x63, 0x63, 0x63, 0x6b, 0x7f, 0x77, 0x63, 0x00],
        'X' | 'x' => [0x66, 0x66, 0x3c, 0x18, 0x3c, 0x66, 0x66, 0x00],
        'Y' | 'y' => [0x66, 0x66, 0x66, 0x3c, 0x18, 0x18, 0x18, 0x00],
        'Z' | 'z' => [0x7e, 0x06, 0x0c, 0x18, 0x30, 0x60, 0x7e, 0x00],
        _ => {
            // Deterministic distinct 8x8 glyph box for punctuation.
            let b = (ch as u32 & 0x7f) as u8;
            [0x7e, 0x42, 0x42 | ((b & 0x0f) << 1), 0x42, 0x42 | ((b >> 3) << 1), 0x42, 0x7e, 0x00]
        }
    }
}
