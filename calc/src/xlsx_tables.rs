//! Tables of an Office Open XML workbook (ECMA-376 part 1, 18.5; 259-APP-0297): formulas name their parts,
//! `Table1[[#This Row],[Price]]`, and `calc` has them as the cells they stand for.
use crate::formula::{column_name, office_prefix, Area};
use crate::package::{owned, said};
use crate::xml::{local, Event, Reader};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A table: its cells with the names of its columns and its sums, and how many rows those are.
pub(crate) struct Table { name: String, sheet: String, area: Area, heads: u32, sums: u32, columns: Vec<String> }

impl Table {
    /// One of `xl/tables`; `sheet`: the name of the one it is on, `area` reads a reference on it.
    pub fn read(bytes: &[u8], sheet: &str, area: &dyn Fn(&str) -> Option<Area>) -> Option<Self> {
        let mut reader = Reader::new(bytes);
        let mut table: Option<Self> = None;
        while let Some(event) = reader.next() {
            let Event::Start(tag) = event else { continue };
            let number = |name: &str, usual: u32| said(&tag, name).and_then(|number| number.parse().ok()).unwrap_or(usual);
            match (local(tag.name), &mut table) {
                (b"table", None) => {
                    let name = owned(&tag, if tag.attribute("displayName").is_some() { "displayName" } else { "name" });
                    table = Some(Self { name, sheet: sheet.into(), area: area(said(&tag, "ref")?)?, heads: number("headerRowCount", 1).min(1), sums: number("totalsRowCount", 0).min(1), columns: Vec::new() });
                }
                (b"tableColumn", Some(table)) => table.columns.push(plain(&owned(&tag, "name"))),
                _ => {}
            }
        }
        table
    }
}

// Ends of lines in a column's name are `_x000a_` in a table and themselves in a formula: any space is one here.
fn plain(name: &str) -> String { name.replace("_x000a_", " ").replace("_x000A_", " ").replace("_x000d_", "").replace("_x000D_", "").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase() }

/// The formula with its tables' parts as cells, in the row `row`; None: it names a table there is none of.
pub(crate) fn without_tables(formula: &str, row: u32, tables: &[Table]) -> Option<String> {
    let mut out = String::with_capacity(formula.len());
    let mut left = formula;
    let mut quote = None;
    while let Some(c) = left.chars().next() {
        if let Some(open) = quote { if c == open { quote = None; } } else {
            if matches!(c, '"' | '\'') { quote = Some(c); }
            if c == '[' {
                let name = out.len() - out.chars().rev().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\')).map(char::len_utf8).sum::<usize>();
                let table = tables.iter().find(|table| !table.name.is_empty() && table.name.to_lowercase() == out[name..].to_lowercase())?;
                let end = closed(left)?;
                let cells = part(&left[1..end - 1], row, table)?;
                out.truncate(name);
                out += &cells;
                left = &left[end..];
                continue;
            }
        }
        out.push(c);
        left = &left[c.len_utf8()..];
    }
    Some(out)
}

// Where the bracket that begins the text is closed, after it; `'` is before a sign that means nothing.
fn closed(text: &str) -> Option<usize> {
    let (mut depth, mut skipped) = (0, false);
    for (at, c) in text.char_indices() {
        if skipped { skipped = false; continue; }
        match c { '\'' => skipped = true, '[' => depth += 1, ']' => { depth -= 1; if depth == 0 { return Some(at + 1); } } _ => {} }
    }
    None
}

fn part(inside: &str, row: u32, table: &Table) -> Option<String> {
    // `Col` alone, or some of `[#This Row]`, `[Col]` and `[Col]:[Col]`.
    let mut parts = Vec::new();
    if inside.trim_start().starts_with('[') {
        let mut left = inside.trim();
        while !left.is_empty() {
            let end = closed(left)?;
            parts.push(&left[1..end - 1]);
            left = left[end..].trim_start();
            if let Some(rest) = left.strip_prefix(':') { left = rest.trim_start(); if !left.starts_with('[') { return None; } } else if let Some(rest) = left.strip_prefix(',') { left = rest.trim_start(); }
        }
    } else if !inside.trim().is_empty() { parts.push(inside); }
    let (mut heads, mut data, mut sums, mut this, mut columns) = (false, false, false, false, Vec::new());
    for part in parts {
        match part.trim().to_lowercase().as_str() {
            "#all" => (heads, data, sums) = (true, true, true), "#headers" => heads = true, "#data" => data = true, "#totals" => sums = true, "#this row" => this = true,
            _ => {
                let (mut name, mut skipped) = (String::new(), false);
                for c in part.chars() { if c == '\'' && !skipped { skipped = true; } else { name.push(c); skipped = false; } }
                let name = plain(&name);
                columns.push(table.columns.iter().position(|other| *other == name)? as u32);
            }
        }
    }
    let area = table.area;
    let (first, last) = (area.rows.0 + table.heads, area.rows.1.checked_sub(table.sums)?);
    if this {
        // The row the formula is in, which moves with it.
        if !(first..=last).contains(&row) || heads || data || sums { return None; }
    }
    let rows = match (heads, data || !(heads || sums), sums) {
        (true, true, true) => (area.rows.0, area.rows.1), (true, true, false) => (area.rows.0, last), (false, true, true) => (first, area.rows.1), (false, true, false) => (first, last),
        (true, false, false) if table.heads > 0 => (area.rows.0, area.rows.0), (false, false, true) if table.sums > 0 => (area.rows.1, area.rows.1), _ => return None,
    };
    let columns = match columns.as_slice() { [] => (0, area.width() - 1), [one] => (*one, *one), [from, to] => (*from.min(to), *from.max(to)), _ => return None };
    let corner = |column: u32, at: u32| if this { format!("${}{}", column_name(area.columns.0 + column), row + 1) } else { format!("${}${}", column_name(area.columns.0 + column), at + 1) };
    let (from, to) = (corner(columns.0, rows.0), corner(columns.1, rows.1));
    Some(if from == to { format!("{}{}", office_prefix(&table.sheet), from) } else { format!("{}{}:{}", office_prefix(&table.sheet), from, to) })
}
