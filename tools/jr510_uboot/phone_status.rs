//! Read-only status beside the enrolled frost panel's cutout (100005-MOB-0076).
use super::tui::{Grid, Rect, Style};
use alloc::{format, string::String};

const PANEL: (usize, usize) = (720, 1650);
const STRIP: usize = 80;
const TEXT: Style = Style::new(0xe7f4ff, 0x091824);
const LIVE: Style = Style::new(0x81e4ca, 0x091824);
const MUTED: Style = Style::new(0xbacbdb, 0x091824);
const LOW: Style = Style::new(0xffc282, 0x091824);

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Status {
    pub minute: Option<usize>,
    pub link: Option<Link>,
    pub cpu: Option<u8>,
    pub battery: Option<u8>,
}

// A missed five-second sample is tolerable for one more interval.
pub fn recent(percent: u8, age_ms: u32) -> bool { percent <= 100 && age_ms <= 10_000 }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Link { Wired, Wifi, Both, Down }

impl Link {
    // A missing answer is not a disconnected interface.
    pub fn read(wired: Option<bool>, wifi: Option<bool>) -> Option<Self> {
        match (wired, wifi) {
            (Some(true), Some(true)) => Some(Self::Both),
            (Some(true), _) => Some(Self::Wired),
            (_, Some(true)) => Some(Self::Wifi),
            (Some(false), _) | (_, Some(false)) => Some(Self::Down),
            _ => None,
        }
    }
}

// Two fresh aggregate scheduler counters. Forget the baseline on a missed sample or resume.
pub fn load(last: &mut Option<(u64, u64)>, now: Option<(u64, u64)>) -> Option<u8> {
    let (a, b) = core::mem::replace(last, now)?;
    let (busy, idle) = now?;
    let busy = busy.checked_sub(a)? as u128;
    let total = busy + idle.checked_sub(b)? as u128;
    (total != 0).then(|| (busy * 100 / total) as u8)
}

// A silent display should not cause repeated desktop rebuilds after a turn.
#[derive(Default)]
pub struct MarginRetry {
    next: Option<usize>,
    wait: usize,
}

impl MarginRetry {
    pub fn begin(&mut self, now: usize, missing: bool) {
        self.wait = 2_000;
        self.next = missing.then(|| now.saturating_add(self.wait));
    }

    pub fn poll(&mut self, now: usize, read: impl FnOnce() -> Option<[u16; 5]>) -> Option<[u16; 5]> {
        if now < self.next? { return None; }
        let edges = read();
        self.wait = (self.wait * 2).min(30_000);
        self.next = edges.is_none().then(|| now.saturating_add(self.wait));
        edges
    }
}

// After a turn with no reply, keep both possible camera edges clear until display answers.
pub fn margins(phone: bool, pixels: (usize, usize), board: Option<[u16; 5]>) -> Option<[u16; 5]> {
    board.or_else(|| phone.then_some(if pixels.0 < pixels.1 { [80, 0, 80, 0, 68] } else { [0, 80, 0, 80, 68] }))
}

// Use the same cell edges as the bars, including the terminal's centring pixels (100005-MOB-0080).
pub fn wallpaper_area(desk: Rect, (cw, ch): (usize, usize), (x, y): (usize, usize)) -> (usize, usize, usize, usize) {
    (x + desk.x * cw, y + desk.y * ch, desk.w * cw, desk.h * ch)
}

#[derive(Clone, Copy, Debug)]
pub struct Strip { pub first: Rect, pub second: Rect, pub side: bool }

impl Strip {
    // BOE native coordinates. Leave the centre 112 pixels and the compositor's top-right marks clear.
    pub fn fit(pixels: (usize, usize), cell: (usize, usize), origin: (usize, usize), edges: [u16; 5], desk: Rect) -> Option<Self> {
        let [t, r, b, l, radius] = edges;
        if !(40..=68).contains(&radius) || !matches!(cell, (8, 16) | (12, 24) | (16, 32)) { return None; }
        let side = match [t, r, b, l] {
            [80, 0, 0, 0] | [0, 0, 80, 0] if pixels == PANEL => false,
            [0, 80, 0, 0] | [0, 0, 0, 80] if pixels == (PANEL.1, PANEL.0) => true,
            _ => return None,
        };
        let (cw, ch) = cell;
        let (ox, oy) = origin;
        let (cols, rows) = (pixels.0 / cw, pixels.1 / ch);
        if ox > pixels.0 % cw || oy > pixels.1 % ch { return None; }
        let (first, second) = if side {
            // Whole columns, including the centred grid's one-pixel gutter at 200%.
            let width = STRIP / cw;
            let x = if l != 0 { 0 } else { cols - width };
            if (l != 0 && desk.x < width) || (r != 0 && desk.right() > x) { return None; }
            let upper = (200 - oy) / ch;
            let lower = (520 - oy) / ch;
            (Rect::new(x, upper - 1, width, 3), Rect::new(x, lower - 1, width, 3))
        } else {
            let y = if t != 0 { (STRIP - oy) / ch / 2 } else { rows - 1 - (STRIP - oy) / ch / 2 };
            if (t != 0 && desk.y <= y) || (b != 0 && desk.bottom() > y) { return None; }
            let band = |left: usize, right: usize| {
                let x = (left - ox).div_ceil(cw);
                Rect::new(x, y, (right - ox) / cw - x, 1)
            };
            (band(72, 304), band(416, 648))
        };
        Some(Self { first, second, side })
    }

    pub fn draw_supply(&self, grid: &mut Grid, s: Status, plugged: bool) {
        let time = s.minute.filter(|&m| m < 1440).map(|m| format!("{:02}:{:02}", m / 60, m % 60));
        let network = s.link.map(|link| match link {
            Link::Wired => ("USB", LIVE),
            Link::Wifi => ("Wi-Fi", LIVE),
            Link::Both => ("USB+WiFi", LIVE),
            Link::Down => ("OFF", MUTED),
        });
        let cpu = percent(s.cpu);
        let battery = percent(s.battery).map(|p| format!("▮{p}"));
        // Only the supervisor knows the deadline. Show the action without guessing a countdown.
        let alert = match (plugged, s.battery) {
            (false, Some(0..=3)) => Some("PLUG!"),
            (false, Some(4..=5)) => Some("LOW!"),
            (false, Some(6..=10)) => Some("LOW"),
            _ => None,
        };
        let power = if plugged { LIVE } else if alert.is_some() { LOW } else { TEXT };
        let (a, b) = (self.first, self.second);
        if self.side {
            if let Some(t) = time { grid.text_centered(a, a.y, &t, TEXT); }
            if s.link == Some(Link::Both) {
                grid.text_centered(a, a.y + 1, "USB", LIVE);
                grid.text_centered(a, a.y + 2, "Wi-Fi", LIVE);
            } else if let Some((link, style)) = network { grid.text_centered(a, a.y + 1, link, style); }
            if let Some(message) = alert {
                grid.text_centered(b, b.y, message, LOW);
                grid.text_centered(b, b.y + 1, "POWER", LOW);
            } else if let Some(p) = cpu {
                grid.text_centered(b, b.y, "CPU", MUTED);
                grid.text_centered(b, b.y + 1, &p, TEXT);
            }
            if let Some(p) = battery { grid.text_centered(b, b.y + 2, &p, power); }
        } else {
            if let Some(t) = time { grid.text(a.x, a.y, &t, TEXT); }
            if let Some((link, style)) = network { grid.text_right(a.right(), a.y, link, style); }
            if let Some(message) = alert { grid.text(b.x, b.y, message, LOW); }
            else if let Some(p) = cpu { grid.text(b.x, b.y, &format!("CPU {p}"), MUTED); }
            if let Some(p) = battery { grid.text_right(b.right(), b.y, &p, power); }
        }
    }
}

fn percent(value: Option<u8>) -> Option<String> {
    value.filter(|&n| n <= 100).map(|n| format!("{n}%"))
}
