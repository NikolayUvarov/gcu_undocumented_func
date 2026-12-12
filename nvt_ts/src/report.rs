//! A Novatek touch report and what the pointer makes of it. The report is the event buffer's first 65 bytes
//! (nvt_ts_work_func): ten slots of six bytes (the touch's ID in bits 7:3 and its state in 2:0, 1 entering and 2
//! moving; X in byte 1 and bits 7:4 of byte 3, Y in byte 2 and bits 3:0; width; pressure, the first two slots' high
//! bytes at 62 and 63) and a checksum at 64, the negated sum of the bytes before it. Six bytes of 0x77 are the
//! firmware's handshake after an ESD event; of 0xFD or 0xFE, its watchdog's. The pointer follows the first finger down,
//! as a tablet's absolute pointer with the left button held, and lets go where it was lifted. No `mind` here:
//! tests/nvt_ts_host.rs.
#![allow(dead_code)]

pub const BYTES: usize = 65;
pub const SLOTS: usize = 10;
pub const PRESSURE_MAX: u16 = 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Finger { pub id: u8, pub x: u16, pub y: u16, pub width: u8, pub pressure: u16 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    Fingers([Finger; SLOTS], usize),
    /// The firmware's handshake after an ESD event (0x77 x 6).
    Handshake,
    /// Its watchdog's pattern (0xFD or 0xFE x 6).
    Watchdog,
    /// The checksum differs: (computed, read).
    Checksum(u8, u8),
}

/// The negated sum of the bytes before the last.
pub fn checksum(report: &[u8; BYTES]) -> u8 { report[..BYTES - 1].iter().fold(0u8, |s, &b| s.wrapping_add(b)).wrapping_neg() }

/// A report read; fingers past (`x_max`, `y_max`) are dropped, as the frost driver drops them.
pub fn parse(r: &[u8; BYTES], x_max: u16, y_max: u16) -> Report {
    if r[..6].iter().all(|&b| b == 0x77) { return Report::Handshake; }
    if r[..6].iter().all(|&b| b == 0xFD || b == 0xFE) { return Report::Watchdog; }
    let sum = checksum(r);
    if sum != r[BYTES - 1] { return Report::Checksum(sum, r[BYTES - 1]); }
    let mut fingers = [Finger::default(); SLOTS];
    let mut count = 0;
    for slot in 0..SLOTS {
        let p = 6 * slot;
        let id = r[p] >> 3;
        if id == 0 || id as usize > SLOTS || !matches!(r[p] & 0x07, 1 | 2) { continue; }
        let x = (r[p + 1] as u16) << 4 | (r[p + 3] >> 4) as u16;
        let y = (r[p + 2] as u16) << 4 | (r[p + 3] & 0x0F) as u16;
        if x > x_max || y > y_max { continue; }
        let pressure = if slot < 2 { (r[p + 5] as u16 | (r[62 + slot] as u16) << 8).min(PRESSURE_MAX) } else { r[p + 5] as u16 };
        fingers[count] = Finger { id, x, y, width: r[p + 4].max(1), pressure: pressure.max(1) };
        count += 1;
    }
    Report::Fingers(fingers, count)
}

/// What the pointer sends: a position as a share of the screen (0 to `scale` - 1) and whether the button is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move { pub x: usize, pub y: usize, pub pressed: bool }

/// The finger the pointer follows, and where it last was.
pub struct Pointer { pub x_max: u16, pub y_max: u16, pub scale: usize, held: Option<u8>, at: (usize, usize) }

impl Pointer {
    pub fn new(x_max: u16, y_max: u16, scale: usize) -> Self { Pointer { x_max: x_max.max(2), y_max: y_max.max(2), scale, held: None, at: (0, 0) } }

    fn share(&self, value: u16, max: u16) -> usize { (value.min(max - 1) as usize * (self.scale - 1)) / (max as usize - 1) }

    /// Whether a finger is down.
    pub fn down(&self) -> bool { self.held.is_some() }

    /// One report's fingers; `out` gets a move when the followed finger came down, moved or was lifted.
    pub fn feed(&mut self, fingers: &[Finger], out: &mut impl FnMut(Move)) {
        let followed = self.held.and_then(|id| fingers.iter().find(|f| f.id == id))
            .or_else(|| if self.held.is_none() { fingers.iter().min_by_key(|f| f.id) } else { None });
        match followed {
            Some(f) => {
                let at = (self.share(f.x, self.x_max), self.share(f.y, self.y_max));
                if self.held != Some(f.id) || at != self.at {
                    self.held = Some(f.id);
                    self.at = at;
                    out(Move { x: at.0, y: at.1, pressed: true });
                }
            }
            None => if self.held.take().is_some() { out(Move { x: self.at.0, y: self.at.1, pressed: false }); }
        }
    }
}
