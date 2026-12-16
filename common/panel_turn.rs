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
