//! The cells of a web page's table in their rows and columns (258-APP-0353): what spans more than there is, rows and columns
//! in which nothing begins, and places without a cell. No system calls: tested on the host by tests/write_web_host.rs.
use crate::doc::{Align, Id};
use alloc::vec::Vec;

/// The most columns of a table; one with more is none, as is one with far more places than cells.
const COLUMNS: usize = 1000;
const SPARE: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part { Head, Body, Foot }

/// A cell as the page has it; `strong`: a `<th>`.
#[derive(Clone, Copy, Debug)]
pub struct Spot { pub row: u32, pub column: u16, pub down: u16, pub across: u16, pub strong: bool, pub head: bool, pub align: Align, /** How it looks. */ pub walls: Id }

#[derive(Default)]
pub struct Grid { /** The cells in their order. */ pub spots: Vec<Spot>, rows: u32, column: usize, /** Until which row each column is taken. */ until: Vec<u32>, parts: Vec<(u32, Part)>, /** It is no table that could be shown. */ broken: bool }

impl Grid {
    pub fn part(&mut self, part: Part) { self.parts.push((self.rows, part)); }
    pub fn row(&mut self) { self.rows += 1; self.column = 0; }
    /// One more cell of the row; `down` 0: to the end of its part.
    pub fn cell(&mut self, down: u16, across: u16, strong: bool, align: Align, walls: Id) {
        if self.rows == 0 { self.row(); }
        let row = self.rows - 1;
        while self.until.get(self.column).is_some_and(|&until| until > row) { self.column += 1; }
        let end = self.column + usize::from(across.max(1));
        if end > COLUMNS { self.broken = true; self.spots.push(Spot { row, column: 0, down: 1, across: 1, strong, head: false, align, walls }); return; }
        let down = if down == 0 { u16::MAX } else { down };
        if self.until.len() < end { self.until.resize(end, 0); }
        for until in &mut self.until[self.column..end] { *until = (*until).max(row.saturating_add(u32::from(down))); }
        self.spots.push(Spot { row, column: self.column as u16, down, across: across.max(1), strong, head: false, align, walls });
        self.column = end;
    }

    /// The cells as a table has them, in the order they were given, and those to be added; none if it is no table. `exact`: the
    /// page was written by `write`, whose tables are whole.
    pub fn settled(mut self, exact: bool) -> Option<(Vec<Spot>, Vec<Spot>)> {
        if self.broken || self.spots.is_empty() { return None; }
        let rows = self.rows;
        let end = |nth: usize| self.parts.get(nth + 1).map_or(rows, |part| part.0);
        let part = |row: u32| self.parts.iter().rposition(|part| part.0 <= row);
        for spot in &mut self.spots {
            let end = if exact { rows } else { part(spot.row).map_or(self.parts.first().map_or(rows, |part| part.0), end) };
            spot.down = u32::from(spot.down).min(end - spot.row) as u16;
        }
        // The head stands first and the foot last, wherever the page has them; a head further down is none.
        let first = self.parts.iter().position(|part| part.1 == Part::Head);
        let rank = |row: u32| part(row).map_or(1, |nth| match self.parts[nth].1 { Part::Head if first.is_some_and(|first| self.parts[first..=nth].iter().all(|part| part.1 == Part::Head)) => 0, Part::Foot if !exact => 2, _ => 1 });
        let ranks: Vec<u8> = (0..rows).map(rank).collect();
        let [headed, bodies] = [0, 1].map(|rank| ranks.iter().filter(|&&one| one <= rank).count() as u32);
        let mut order: Vec<u32> = (0..rows).collect();
        order.sort_by_key(|&row| ranks[row as usize]);
        let mut place = alloc::vec![0; rows as usize];
        for (to, &row) in order.iter().enumerate() { place[row as usize] = to as u32; }
        for spot in &mut self.spots { spot.row = place[spot.row as usize]; }
        // What is spanned twice is the first one's.
        let columns = self.until.len();
        // Its head is what is said to be one, or the first rows that have nothing but `<th>`.
        let mut heads = headed;
        if heads == 0 {
            let (mut spotted, mut plain) = (alloc::vec![false; bodies as usize], bodies);
            for spot in self.spots.iter().filter(|spot| spot.row < bodies) { spotted[spot.row as usize] = true; if !spot.strong { plain = plain.min(spot.row); } }
            heads = plain.min(spotted.iter().position(|spotted| !spotted).map_or(bodies, |row| row as u32));
            if heads == rows { heads = heads.min(1); }
        }
        let heads = if exact { heads } else { self.spots.iter().filter(|spot| spot.row < heads).map(|spot| spot.row + u32::from(spot.down)).max().unwrap_or(0) };
        // Rows and columns that no cell is in, and columns in which none begins, are not there.
        let (mut used, mut begun) = (alloc::vec![false; rows as usize], alloc::vec![false; columns]);
        for spot in &self.spots { for row in spot.row..spot.row + u32::from(spot.down) { used[row as usize] = true; } begun[usize::from(spot.column)] = true; }
        if exact { begun.fill(true); }
        let place: Vec<u32> = used.iter().scan(0, |at, &used| { let now = *at; *at += u32::from(used); Some(now) }).collect();
        let high = used.iter().take(heads as usize).filter(|&&used| used).count() as u32;
        let shift: Vec<u16> = begun.iter().scan(0, |at, &begun| { let now = *at; *at += u16::from(begun); Some(now) }).collect();
        let (rows, columns) = (used.iter().filter(|&&used| used).count(), usize::from(*shift.last()? + u16::from(*begun.last()?)));
        if rows.saturating_mul(columns) > 4 * self.spots.len() + SPARE { return None; }
        let mut taken = alloc::vec![false; rows * columns];
        for spot in &mut self.spots {
            spot.head = spot.row < heads;
            let last = usize::from(spot.column + spot.across) - 1;
            (spot.across, spot.column) = (shift[last] + u16::from(begun[last]) - shift[usize::from(spot.column)], shift[usize::from(spot.column)]);
            spot.row = place[spot.row as usize];
            let (row, column) = (spot.row as usize, usize::from(spot.column));
            // As far as nothing else is there.
            let free = |row: usize, across: usize, taken: &[bool]| taken[row * columns + column..row * columns + column + across].iter().take_while(|&&taken| !taken).count();
            spot.across = free(row, usize::from(spot.across), &taken) as u16;
            if spot.across == 0 { return None; }
            spot.down = (row..(row + usize::from(spot.down)).min(rows)).take_while(|&row| free(row, usize::from(spot.across), &taken) == usize::from(spot.across)).count() as u16;
            for row in row..row + usize::from(spot.down) { taken[row * columns + column..row * columns + column + usize::from(spot.across)].fill(true); }
        }
        // Where a column's cells all stand alike, so does its head that says nothing, and what is added to it.
        let mut stand = alloc::vec![None; columns];
        for spot in self.spots.iter().filter(|spot| !exact && !spot.head) { let one = &mut stand[usize::from(spot.column)]; *one = Some(if one.is_none_or(|align| align == spot.align) { spot.align } else { Align::Own }); }
        let stands = |column: usize| stand[column].unwrap_or(Align::Own);
        for spot in self.spots.iter_mut().filter(|spot| spot.head && spot.across == 1 && spot.align == Align::Own) { spot.align = stands(usize::from(spot.column)); }
        let more = taken.iter().enumerate().filter(|(_, taken)| !**taken).map(|(at, _)| { let row = (at / columns) as u32; Spot { row, column: (at % columns) as u16, down: 1, across: 1, strong: false, head: row < high, align: stands(at % columns), walls: 0 } }).collect();
        Some((self.spots, more))
    }
}
