//! The pictures in their order and where the grid shows them (267-APP-0281): a heading for each day or directory, and under
//! it rows of tiles. No system calls: tested on the host by tests/gallery_host.rs.
use crate::names;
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

/// A tile's size and the space between two, in pixels; a heading's height.
pub const TILE: (usize, usize) = (168, 128);
pub const GAP: usize = 8;
pub const HEAD: usize = 32;

/// A row: its top, its first picture and how many there are; none in a heading's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row { pub y: usize, pub first: usize, pub count: usize }

impl Row { pub fn height(&self) -> usize { if self.count == 0 { HEAD } else { TILE.1 + GAP } } }

#[derive(Clone, Debug, Default)]
pub struct Layout { pub left: usize, pub rows: Vec<Row>, pub height: usize }

impl Layout {
    pub fn new(width: usize, groups: &[usize]) -> Self {
        let cols = ((width.saturating_sub(GAP)) / (TILE.0 + GAP)).max(1);
        let left = width.saturating_sub(cols * (TILE.0 + GAP) - GAP) / 2;
        let (mut rows, mut y, mut first): (Vec<Row>, usize, usize) = (Vec::new(), 0, 0);
        for &len in groups {
            let mut add = |first: usize, count: usize| { let row = Row { y, first, count }; y += row.height(); rows.push(row); };
            add(first, 0);
            for from in (0..len).step_by(cols) { add(first + from, cols.min(len - from)); }
            first += len;
        }
        Self { left, rows, height: y }
    }

    /// The rows that show in `height` pixels from `top` on.
    pub fn shown(&self, top: usize, height: usize) -> &[Row] {
        let from = self.rows.partition_point(|row| row.y + row.height() <= top);
        let to = self.rows.partition_point(|row| row.y < top + height);
        &self.rows[from.min(to)..to]
    }

    /// The row of tiles a picture is in.
    fn row(&self, index: usize) -> Option<usize> {
        let at = self.rows.partition_point(|row| row.first <= index).checked_sub(1)?;
        (self.rows[at].count > 0 && index < self.rows[at].first + self.rows[at].count).then_some(at)
    }

    /// The upper left corner of a picture's tile.
    pub fn place(&self, index: usize) -> Option<(usize, usize)> { let row = self.rows[self.row(index)?]; Some((self.left + (index - row.first) * (TILE.0 + GAP), row.y)) }

    /// The picture whose tile (x, y) is in.
    pub fn at(&self, x: usize, y: usize) -> Option<usize> {
        let row = self.rows.get(self.rows.partition_point(|row| row.y <= y).checked_sub(1)?)?;
        let column = x.checked_sub(self.left)? / (TILE.0 + GAP);
        (column < row.count && y < row.y + TILE.1 && (x - self.left) % (TILE.0 + GAP) < TILE.0).then_some(row.first + column)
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
        self.clamp(top.max((row.y + TILE.1 + GAP).saturating_sub(height)).min(from), height)
    }

    pub fn clamp(&self, top: usize, height: usize) -> usize { top.min(self.height.saturating_sub(height)) }
}
