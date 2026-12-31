//! The pictures in their order and where the grid shows them (267-APP-0281): a heading for each day or directory, and under
//! it rows of tiles. No system calls: tested on the host by tests/gallery_host.rs.
use crate::names;
use crate::picture::shrunk;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A picture's file: its path, its size and when it was last written, a FAT stamp.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct File { pub path: String, pub size: u32, pub modified: u32 }

/// The newest first under the day they were written on, or under their directories.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order { #[default] Date, Folder }

impl Order {
    pub fn next(self) -> Self { match self { Order::Date => Order::Folder, Order::Folder => Order::Date } }
    pub fn name(self) -> &'static str { match self { Order::Date => "by date", Order::Folder => "by folder" } }

    pub fn compare(self, a: &File, b: &File) -> core::cmp::Ordering {
        let folders = if self == Order::Folder { names::part(&a.path).0.cmp(names::part(&b.path).0) } else { core::cmp::Ordering::Equal };
        folders.then(b.modified.cmp(&a.modified)).then_with(|| a.path.cmp(&b.path))
    }

    /// Whether the two are under one heading.
    fn together(self, a: &File, b: &File) -> bool { match self { Order::Date => a.modified >> 16 == b.modified >> 16, Order::Folder => names::part(&a.path).0 == names::part(&b.path).0 } }

    pub fn heading(self, file: &File) -> String {
        match self {
            Order::Folder => { let dir = names::part(&file.path).0; String::from(if dir.is_empty() { "/" } else { dir }) }
            Order::Date => day(file.modified),
        }
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// `24 December 2026`, or that there is no telling.
pub fn day(modified: u32) -> String {
    let date = modified >> 16;
    match MONTHS.get(((date >> 5) & 15).wrapping_sub(1) as usize) { Some(month) if date & 31 > 0 => format!("{} {} {}", date & 31, month, 1980 + (date >> 9)), _ => String::from("no date") }
}

/// The files of each heading there is, by their number.
pub fn groups(files: &[File], order: Order) -> Vec<usize> { files.chunk_by(|a, b| order.together(a, b)).map(<[File]>::len).collect() }

/// The least width of a tile at each of the sizes there are; at the first a thumbnail is as large as it was made.
pub const TILES: [usize; 3] = [168, 128, 88];
/// The space between two tiles, and the frame round a thumbnail in its own, in pixels; a heading's height.
pub const GAP: usize = 8;
const FRAME: usize = 4;
pub const HEAD: usize = 32;
/// So many across there are at least, if the tiles are not of a size asked for.
const ACROSS: usize = 3;

/// How the grid is wished: its order, and which of the sizes its tiles have; none: by the width there is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wish { pub order: Order, pub tiles: Option<usize> }

/// The file it is kept in, in the program's own directory, and how that begins.
pub const WISH: &str = "grid";
const MARK: &str = "MIND GALLERY GRID 1\n";

impl Wish {
    /// That of a file; what says nothing is as it is at the first start.
    pub fn read(data: &[u8]) -> Self {
        let mut wish = Self::default();
        for line in core::str::from_utf8(data).ok().and_then(|text| text.strip_prefix(MARK)).unwrap_or("").lines() {
            match line.split_once(' ') {
                Some(("order", "folder")) => wish.order = Order::Folder,
                Some(("tiles", size)) => wish.tiles = size.parse().ok().filter(|&size| size < TILES.len()),
                _ => {}
            }
        }
        wish
    }
    pub fn write(self) -> String {
        let order = match self.order { Order::Date => "date", Order::Folder => "folder" };
        format!("{}order {}\n{}", MARK, order, self.tiles.map_or(String::new(), |size| format!("tiles {}\n", size)))
    }

    /// Which of the sizes the tiles have in a grid so wide: the one asked for, or the largest that leaves enough of them across.
    pub fn size(self, width: usize) -> usize { self.tiles.unwrap_or_else(|| TILES.iter().position(|&tile| across(width, tile) >= ACROSS).unwrap_or(TILES.len() - 1)) }
}

fn across(width: usize, tile: usize) -> usize { (width.saturating_sub(GAP) / (tile + GAP)).max(1) }

/// A row: its top, its first picture and how many there are, none in a heading's; its height with the space under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row { pub y: usize, pub first: usize, pub count: usize, pub height: usize }

/// `tile` is the size of each.
#[derive(Clone, Debug, Default)]
pub struct Layout { pub left: usize, pub tile: (usize, usize), pub rows: Vec<Row>, pub height: usize }

impl Layout {
    /// The rows in a grid so wide, of tiles of one of the `TILES`: they are wider when that leaves less of it empty, but never than the first.
    pub fn new(width: usize, groups: &[usize], size: usize) -> Self {
        let cols = across(width, TILES[size]);
        let wide = (width.saturating_sub(GAP) / cols).saturating_sub(GAP).clamp(TILES[size], TILES[0]);
        let tile = (wide, (wide - 2 * FRAME) * 3 / 4 + 2 * FRAME);
        let left = width.saturating_sub(cols * (wide + GAP) - GAP) / 2;
        let (mut rows, mut y, mut first): (Vec<Row>, usize, usize) = (Vec::new(), 0, 0);
        for &len in groups {
            let mut add = |first: usize, count: usize| { let height = if count == 0 { HEAD } else { tile.1 + GAP }; rows.push(Row { y, first, count, height }); y += height; };
            add(first, 0);
            for from in (0..len).step_by(cols) { add(first + from, cols.min(len - from)); }
            first += len;
        }
        Self { left, tile, rows, height: y }
    }

    /// The size a thumbnail is shown at.
    pub fn fitted(&self, size: (usize, usize)) -> (usize, usize) { shrunk(size, (self.tile.0 - 2 * FRAME, self.tile.1 - 2 * FRAME)) }

    /// The rows that show in `height` pixels from `top` on.
    pub fn shown(&self, top: usize, height: usize) -> &[Row] {
        let from = self.rows.partition_point(|row| row.y + row.height <= top);
        let to = self.rows.partition_point(|row| row.y < top + height);
        &self.rows[from.min(to)..to]
    }

    /// The row of tiles a picture is in.
    fn row(&self, index: usize) -> Option<usize> {
        let at = self.rows.partition_point(|row| row.first <= index).checked_sub(1)?;
        (self.rows[at].count > 0 && index < self.rows[at].first + self.rows[at].count).then_some(at)
    }

    /// The upper left corner of a picture's tile.
    pub fn place(&self, index: usize) -> Option<(usize, usize)> { let row = self.rows[self.row(index)?]; Some((self.left + (index - row.first) * (self.tile.0 + GAP), row.y)) }

    /// The picture whose tile (x, y) is in.
    pub fn at(&self, x: usize, y: usize) -> Option<usize> {
        let row = self.rows.get(self.rows.partition_point(|row| row.y <= y).checked_sub(1)?)?;
        let column = x.checked_sub(self.left)? / (self.tile.0 + GAP);
        (column < row.count && y < row.y + self.tile.1 && (x - self.left) % (self.tile.0 + GAP) < self.tile.0).then_some(row.first + column)
    }

    /// The picture so many rows below (or above) in the same column, or the row's last.
    pub fn step(&self, index: usize, by: isize) -> usize {
        let Some(from) = self.row(index) else { return index };
        let column = index - self.rows[from].first;
        let (mut at, mut left) = (from, by.unsigned_abs());
        let mut next = from;
        while left > 0 {
            let Some(row) = next.checked_add_signed(by.signum()).filter(|&row| row < self.rows.len()) else { break };
            next = row;
            if self.rows[row].count > 0 { at = row; left -= 1; }
        }
        self.rows[at].first + column.min(self.rows[at].count - 1)
    }

    /// The top nearest to `top` at which the picture's tile shows whole, with the heading above its group's first row.
    pub fn reveal(&self, index: usize, top: usize, height: usize) -> usize {
        let Some(at) = self.row(index) else { return self.clamp(top, height) };
        let (row, above) = (self.rows[at], at.checked_sub(1).map(|at| self.rows[at]).filter(|row| row.count == 0));
        let from = above.map_or(row.y, |head| head.y);
        self.clamp(top.max((row.y + row.height).saturating_sub(height)).min(from), height)
    }

    pub fn clamp(&self, top: usize, height: usize) -> usize { top.min(self.height.saturating_sub(height)) }
}
