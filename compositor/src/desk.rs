// The desk (display.wit 1.7, 177-KRN-0274): the screens laid side by side from the places the shell gave, and each
// screen's own part of a desk the task in front lends, copied 1:1. No device and no memory but its arguments: built on
// the host too (tests/compositor_desk_host.rs).

/// Screens on the desk at most: the first and the two driver screens.
pub const SCREENS: usize = 3;
/// Places kept at most, one for each screen name.
pub const PLACES: usize = 8;
/// A name's bytes at most.
pub const NAME_MAX: usize = 16;

/// A screen's name: 1 to 16 letters, digits and `-`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Name { len: u8, bytes: [u8; NAME_MAX] }

impl Name {
    pub fn new(text: &str) -> Option<Name> {
        let ok = |b: &u8| b.is_ascii_alphanumeric() || *b == b'-';
        if text.is_empty() || text.len() > NAME_MAX || !text.bytes().all(|b| ok(&b)) { return None; }
        let mut name = Name { len: text.len() as u8, bytes: [0; NAME_MAX] };
        name.bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(name)
    }
    pub fn as_str(&self) -> &str { core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("") }
}

/// Where a screen stands against another (display.wit's `side`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side { RightOf, LeftOf, Below, Above }
/// The edge the two share beside it: the top or left (`Start`), the bottom or right (`End`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align { Start, End }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Place { name: Name, side: Side, other: Name, align: Align }

/// A screen offered: the caller's tag for it, its name and size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Offered { pub id: usize, pub name: Name, pub width: usize, pub height: usize }

/// A screen laid on the desk: the caller's tag, its name, size and top-left corner.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Laid { pub id: usize, pub name: Name, pub width: usize, pub height: usize, pub x: usize, pub y: usize }

/// The places kept, and the layout's generation.
pub struct Desk { places: [Option<Place>; PLACES], pub generation: u32 }

impl Default for Desk { fn default() -> Desk { Desk { places: [None; PLACES], generation: 1 } } }

impl Desk {
    /// The layout changed: a screen offered, gone, named or placed.
    pub fn changed(&mut self) { self.generation = self.generation.wrapping_add(1).max(1); }

    /// Keeps the place of `name`, replacing its place before; false when `PLACES` other names are kept already.
    pub fn place(&mut self, name: Name, side: Side, other: Name, align: Align) -> bool {
        let new = Place { name, side, other, align };
        let slot = match self.places.iter().position(|p| p.is_some_and(|p| p.name == name)) {
            Some(i) => i,
            None => match self.places.iter().position(Option::is_none) { Some(i) => i, None => return false },
        };
        if self.places[slot] != Some(new) { self.places[slot] = Some(new); self.changed(); }
        true
    }

    /// The screens offered, the first first, laid out into `out`: how many, and the desk's width and height. Each stands
    /// by its place when the screen it names is laid, else right of the one before it in the list, tops aligned; one
    /// that would overlap a screen laid before it, or is left in a loop of places, stands right of the desk.
    pub fn lay(&self, offered: &[Offered], out: &mut [Laid; SCREENS]) -> (usize, usize, usize) {
        let n = offered.len().min(SCREENS);
        if n == 0 { return (0, 0, 0); }
        let mut at: [Option<(i64, i64)>; SCREENS] = [None; SCREENS];
        at[0] = Some((0, 0));
        let size = |i: usize| (offered[i].width as i64, offered[i].height as i64);
        let overlaps = |at: &[Option<(i64, i64)>; SCREENS], i: usize, (x, y): (i64, i64)| {
            let (w, h) = size(i);
            (0..n).any(|j| at[j].is_some_and(|(jx, jy)| { let (jw, jh) = size(j); x < jx + jw && jx < x + w && y < jy + jh && jy < y + h }))
        };
        let right_of_desk = |at: &[Option<(i64, i64)>; SCREENS]| (at.iter().enumerate().filter_map(|(j, a)| a.map(|(x, _)| x + size(j).0)).max().unwrap_or(0), 0);
        let mut progress = true;
        while progress {
            progress = false;
            for i in 1..n {
                if at[i].is_some() { continue; }
                let place = self.places.iter().flatten().find(|p| p.name == offered[i].name);
                let anchor = place.and_then(|p| offered[..n].iter().position(|o| o.name == p.other).filter(|&j| j != i).map(|j| (j, p.side, p.align)));
                let (j, side, align) = anchor.unwrap_or((i - 1, Side::RightOf, Align::Start));
                let Some((ox, oy)) = at[j] else { continue };
                let ((ow, oh), (w, h)) = (size(j), size(i));
                let along = |start: i64, other_len: i64, len: i64| if align == Align::Start { start } else { start + other_len - len };
                let spot = match side {
                    Side::RightOf => (ox + ow, along(oy, oh, h)),
                    Side::LeftOf => (ox - w, along(oy, oh, h)),
                    Side::Below => (along(ox, ow, w), oy + oh),
                    Side::Above => (along(ox, ow, w), oy - h),
                };
                at[i] = Some(if overlaps(&at, i, spot) { right_of_desk(&at) } else { spot });
                progress = true;
            }
        }
        for i in 1..n { if at[i].is_none() { at[i] = Some(right_of_desk(&at)); } }
        let corners = || at[..n].iter().map(|a| a.unwrap_or((0, 0)));
        let (x0, y0) = (corners().map(|c| c.0).min().unwrap_or(0), corners().map(|c| c.1).min().unwrap_or(0));
        let (mut width, mut height) = (0usize, 0usize);
        for (i, (x, y)) in corners().enumerate() {
            let (x, y) = ((x - x0) as usize, (y - y0) as usize);
            let o = offered[i];
            out[i] = Laid { id: o.id, name: o.name, width: o.width, height: o.height, x, y };
            (width, height) = (width.max(x + o.width), height.max(y + o.height));
        }
        (n, width, height)
    }
}

/// The part of the rectangle `x, y, width, height` of the desk that `screen` shows, in the screen's own columns and
/// rows: first column, first row, last column + 1, last row + 1; None when it shows none of it.
pub fn part(screen: &Laid, x: usize, y: usize, width: usize, height: usize) -> Option<(usize, usize, usize, usize)> {
    let (x0, y0) = (x.max(screen.x), y.max(screen.y));
    let (x1, y1) = ((x + width).min(screen.x + screen.width), (y + height).min(screen.y + screen.height));
    (x0 < x1 && y0 < y1).then(|| (x0 - screen.x, y0 - screen.y, x1 - screen.x, y1 - screen.y))
}

/// Each pixel `screen` shows of the rectangle, 1:1: `put(column, row, pixel)` in the screen's own columns and rows, the
/// pixel read from `desk`, `desk_width` pixels a row. A desk too small for the screen's part shows nothing of it.
pub fn show(desk: &[u32], desk_width: usize, screen: &Laid, (x, y, width, height): (usize, usize, usize, usize), mut put: impl FnMut(usize, usize, u32)) {
    let Some((c0, r0, c1, r1)) = part(screen, x, y, width, height) else { return };
    if (screen.y + r1 - 1) * desk_width + screen.x + c1 > desk.len() || screen.x + c1 > desk_width { return; }
    for r in r0..r1 {
        let row = (screen.y + r) * desk_width + screen.x;
        for c in c0..c1 { put(c, r, desk[row + c]); }
    }
}

/// While a desk shows, the shadow holds its first screen at the boot stride, before the compositor's marks.
pub fn capture<'a>(showing: bool, shadow: Option<&'a [u8]>, task: impl FnOnce() -> Option<&'a [u8]>, bytes: usize) -> Option<&'a [u8]> {
    let source = if showing { shadow } else { task() };
    source?.get(..bytes)
}
