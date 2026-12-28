//! How whole columns and rows look (259-APP-0294): places with no cell of their own look as their row does, or else as
//! their column. A cell is held for a place that looks otherwise, even if it has nothing in it.
use crate::book::{Cell, Look, State};
use crate::formula::{Area, At, Shift, COLUMNS, ROWS};
use crate::value::Value;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

/// Styles of columns or of rows, as runs of them one after another: the first, the last and their style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines(Vec<(u32, u32, u16)>);

impl Lines {
    pub const NONE: Self = Self(Vec::new());
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn runs(&self) -> &[(u32, u32, u16)] { &self.0 }
    /// How many lines from the first have a style, or stand before one that has.
    pub fn used(&self) -> u32 { self.0.last().map_or(0, |run| run.1 + 1) }
    pub fn at(&self, line: u32) -> Option<u16> { self.0.get(self.0.partition_point(|run| run.1 < line)).filter(|run| run.0 <= line).map(|run| run.2) }
    // The first line after `line` that may have another style.
    fn end(&self, line: u32) -> u32 { match self.0.get(self.0.partition_point(|run| run.1 < line)) { Some(run) if run.0 <= line => run.1 + 1, Some(run) => run.0, None => u32::MAX } }
    fn push(&mut self, run: (u32, u32, u16)) { match self.0.last_mut() { Some(last) if last.1 + 1 == run.0 && last.2 == run.2 => last.1 = run.1, _ => self.0.push(run) } }
    /// Gives lines a style, or takes it away.
    pub fn set(&mut self, span: (u32, u32), style: Option<u16>) {
        let new = style.map(|style| (span.0, span.1, style));
        // Files have them in their order.
        if self.used() <= span.0 { if let Some(new) = new { self.push(new); } return; }
        let old = core::mem::take(&mut self.0);
        for &(first, last, style) in old.iter().filter(|run| run.0 < span.0) { self.push((first, last.min(span.0 - 1), style)); }
        if let Some(new) = new { self.push(new); }
        for &(first, last, style) in old.iter().filter(|run| run.1 > span.1) { self.push((first.max(span.1 + 1), last, style)); }
    }
    /// The same lines with other styles, only those of `span`.
    fn within(&self, span: (u32, u32), mut to: impl FnMut(u16) -> u16) -> Self {
        let mut lines = Self::NONE;
        for &(first, last, style) in self.0.iter().filter(|run| run.0 <= span.1 && run.1 >= span.0) { lines.push((first.max(span.0), last.min(span.1), to(style))); }
        lines
    }
    /// What the lines of `from` have, over `to`, once and again.
    fn tiled(&self, from: (u32, u32), to: (u32, u32)) -> Self {
        let mut lines = Self::NONE;
        for start in (to.0..=to.1).step_by((from.1 - from.0) as usize + 1) {
            for &(first, last, style) in &self.within(from, |style| style).0 { if start + (first - from.0) <= to.1 { lines.push((start + (first - from.0), (start + (last - from.0)).min(to.1), style)); } }
        }
        lines
    }
    /// After lines were put in or taken out: those put in among some of one style have it too.
    pub fn shifted(&self, shift: Shift) -> Self {
        let end = if shift.rows { ROWS } else { COLUMNS } - 1;
        let mut lines = Self::NONE;
        // Those up to the sheet's end go on to it.
        for &(first, last, style) in &self.0 { if let Some(span) = shift.span((first, last)) { lines.push((span.0, if last == end { end } else { span.1 }, style)); } }
        lines
    }
}

impl Look {
    /// The style of a place that has no cell.
    pub fn style(&self, column: u32, row: u32) -> u16 { if self.rows.is_empty() && self.columns.is_empty() { 0 } else { self.rows.at(row).or_else(|| self.columns.at(column)).unwrap_or(0) } }
    /// Whether these places of a row, none with a cell, all have this style.
    pub fn is_all(&self, columns: (u32, u32), row: u32, style: u16) -> bool { self.rows.at(row).map_or_else(|| spans(columns, &[&self.columns]).iter().all(|span| self.columns.at(span.0).unwrap_or(0) == style), |its| its == style) }
    /// The first row after `row` that is hidden otherwise, or whose style may be another one.
    pub fn alike(&self, row: u32) -> u32 {
        let runs = self.filtered.runs();
        let end = match runs.get(runs.partition_point(|run| run.1 < row)) { Some(run) if run.0 <= row => run.1 + 1, Some(run) => run.0, None => u32::MAX }.min(self.rows.end(row));
        if self.filtered.has(row) { return end; }
        if self.hidden.contains(&row) { (row..end).find(|row| !self.hidden.contains(row)).unwrap_or(end) } else { self.hidden.range(row..).next().map_or(end, |&hidden| end.min(hidden)) }
    }
    /// Whether any row or column has a style.
    pub fn is_lined(&self) -> bool { !self.rows.is_empty() || !self.columns.is_empty() }
    pub(crate) fn line_columns(&mut self, columns: (u32, u32), style: u16) { self.columns.set(columns, Some(style).filter(|&style| style != 0)); }
    // A usual row says so only where a column would look otherwise.
    pub(crate) fn line_rows(&mut self, rows: (u32, u32), style: u16) { let lined = !self.columns.is_empty(); self.rows.set(rows, Some(style).filter(|&style| style != 0 || lined)); }
}

/// How places are to look that no cell is given for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground { columns: Lines, rows: Lines, rest: u16 }

impl Ground {
    pub const USUAL: Self = Self { columns: Lines::NONE, rows: Lines::NONE, rest: 0 };
    pub fn of(look: &Look) -> Self { Self { columns: look.columns.clone(), rows: look.rows.clone(), rest: 0 } }
    pub fn style(&self, at: At) -> u16 { self.rows.at(at.row).or_else(|| self.columns.at(at.column)).unwrap_or(self.rest) }
    /// The ground of `area`, each style another one.
    pub fn turned(look: &Look, area: Area, mut to: impl FnMut(u16) -> u16) -> Self { Self { columns: look.columns.within(area.columns, &mut to), rows: look.rows.within(area.rows, &mut to), rest: to(0) } }
    /// What the places of `from` have, over `to`, once and again.
    pub fn tiled(&self, from: Area, to: Area) -> Self { Self { columns: self.columns.tiled(from.columns, to.columns), rows: self.rows.tiled(from.rows, to.rows), rest: self.rest } }

    /// Has whole columns and rows of `area` look so, as far as they can.
    pub fn lay(&self, look: &mut Look, area: Area) {
        let (columns, rows) = whole(area);
        if columns { for (span, style) in spans(area.columns, &[&self.columns]).into_iter().map(|span| (span, self.columns.at(span.0))) { look.line_columns(span, style.unwrap_or(self.rest)); } }
        if columns && rows { look.rows = Lines::NONE; }
        if rows {
            for span in spans(area.rows, &[&self.rows]) { match self.rows.at(span.0) { Some(style) => look.line_rows(span, style), None if !columns => look.line_rows(span, self.rest), None => {} } }
        }
    }
}

/// Whether the area is whole columns, and whether it is whole rows.
pub fn whole(area: Area) -> (bool, bool) { (area.rows == (0, ROWS - 1), area.columns == (0, COLUMNS - 1)) }

// `span` parted wherever one of these lines begins or ends.
fn spans(span: (u32, u32), lines: &[&Lines]) -> Vec<(u32, u32)> {
    let mut starts = vec![span.0];
    for &(first, last, _) in lines.iter().flat_map(|lines| &lines.0) { starts.extend([first, last + 1].into_iter().filter(|&start| start > span.0 && start <= span.1)); }
    starts.sort_unstable();
    starts.dedup();
    let ends: Vec<u32> = starts.iter().skip(1).map(|start| start - 1).chain([span.1]).collect();
    starts.into_iter().zip(ends).collect()
}

/// The cells that `areas` need to look as `want` has it on a sheet with this look, beside those that are given: none if
/// they are more than `most`. A cell without anything in it is left out where its place looks so by itself.
pub fn settle(look: &Look, want: &Ground, areas: &[Area], mut cells: BTreeMap<At, Cell>, most: u64) -> Option<BTreeMap<At, Cell>> {
    let mut more = 0;
    if want.rest != 0 || want.columns != look.columns || want.rows != look.rows {
        for area in areas {
            let (columns, rows) = (spans(area.columns, &[&look.columns, &want.columns]), spans(area.rows, &[&look.rows, &want.rows]));
            if columns.len() as u64 * rows.len() as u64 > 4 * most { return None; }
            for &(first, last) in &columns {
                for &(top, bottom) in &rows {
                    let style = want.style(At { sheet: area.sheet, column: first, row: top });
                    if style == look.style(first, top) { continue; }
                    more += (last - first + 1) as u64 * (bottom - top + 1) as u64;
                    if more > most { return None; }
                    for column in first..=last { for row in top..=bottom { cells.entry(At { sheet: area.sheet, column, row }).or_insert(Cell { value: Value::Empty, formula: None, style, state: State::Done }); } }
                }
            }
        }
    }
    cells.retain(|at, cell| cell.value != Value::Empty || cell.formula.is_some() || cell.style != look.style(at.column, at.row));
    Some(cells)
}
