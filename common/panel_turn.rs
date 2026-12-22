//! The panel scans in its native orientation. Rotate only the desk, never the firmware pitch (100005-KRN-0385).
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub struct State { pub turn: u8, pub locked: bool }

impl State {
    pub fn set(&mut self, turn: u8, lock: Option<bool>) -> bool {
        if let Some(locked) = lock { self.locked = locked; }
        else if self.locked { return false; }
        if self.turn == turn { return false; }
        self.turn = turn;
        true
    }
}

pub fn size(turn: u8, w: usize, h: usize) -> (usize, usize) {
    if turn & 1 == 0 { (w, h) } else { (h, w) }
}

#[inline(always)]
pub fn scan(turn: u8, w: usize, h: usize, x: usize, y: usize) -> (usize, usize) {
    match turn {
        1 => (w - 1 - y, x),
        2 => (w - 1 - x, h - 1 - y),
        3 => (y, h - 1 - x),
        _ => (x, y),
    }
}

pub fn touch(turn: u8, w: usize, h: usize, x: usize, y: usize) -> (usize, usize) {
    let (cols, rows) = size(turn, w, h);
    scan((4 - turn) & 3, cols, rows, x, y)
}

/// Native panel margins in pixels, in clockwise edge order. Only the explicitly configured board has a cutout.
#[derive(Clone, Copy, Default)]
pub struct Insets { edges: [u16; 4], radius: u16 }

impl Insets {
    pub fn board(profile: &str, size: (usize, usize)) -> Self {
        // Conservative POCO presentation margins pending physical edge calibration (100005-MOB-0071).
        if profile == "panel=poco-c40" && size == (720, 1650) {
            Self { edges: [80, 0, 0, 0], radius: 40 }
        } else { Self::default() }
    }

    pub fn turned(self, turn: u8) -> [u16; 5] {
        let mut edges = self.edges;
        edges.rotate_left(usize::from(turn & 3));
        [edges[0], edges[1], edges[2], edges[3], self.radius]
    }
}

/// One sample in native coordinates. A reader renews the faster cadence for at most one second.
#[derive(Default)]
pub struct Gravity {
    sample: Option<([u16; 3], u64)>,
    requested: Option<u64>,
}

impl Gravity {
    pub fn clear(&mut self) { *self = Self::default(); }

    pub fn publish(&mut self, axes: [u16; 3], at: u64, now: u64) -> Option<bool> {
        if at > now || now - at > 1000 || self.sample.is_some_and(|(_, last)| at <= last)
            || axes.iter().any(|&v| (v as i16).unsigned_abs() > 4000) { return None; }
        self.sample = Some((axes, at));
        Some(self.requested.is_some_and(|t| now.saturating_sub(t) < 1000))
    }

    pub fn read(&mut self, now: u64) -> Option<([u16; 3], u32)> {
        self.requested = Some(now);
        let (axes, at) = self.sample?;
        Some((axes, now.saturating_sub(at).min(u32::MAX as u64) as u32))
    }
}
