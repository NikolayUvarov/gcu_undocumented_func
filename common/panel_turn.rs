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
