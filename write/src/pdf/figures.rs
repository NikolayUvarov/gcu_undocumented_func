//! What is drawn of things that a document has no place for, as a PDF page says it (000-APP-0406).
use super::drawing::{fill, stroke};
use super::file::decimal;
use crate::figure::{Figure, Step, Tint};
use crate::pages::POINT;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;

/// Its parts with their upper left corner at the beginning, `scale` times as large; `clear`: how much of what is behind them those cover
/// that do not cover all, which the page has as `/T` and that number.
pub fn drawn(figure: &Figure, scale: f64, clear: &mut BTreeSet<u8>) -> String {
    // In points, whatever they are scaled by.
    let length = |n: i32| decimal((f64::from(n) * scale * 100.0 / f64::from(POINT) + if n < 0 { -0.5 } else { 0.5 }) as i64, 2);
    let rgb = |tint: &Tint| u32::from_be_bytes([0, tint.ink[0], tint.ink[1], tint.ink[2]]);
    let mut out = String::new();
    let mut there = 255;
    for part in &figure.parts {
        let mut path = String::new();
        for step in &part.steps {
            let (all, sign): (&[i32], &str) = match step { Step::Move(p) => (p, "m"), Step::Line(p) => (p, "l"), Step::Curve(p) => (p, "c"), Step::Close => (&[], "h") };
            for (nth, n) in all.iter().enumerate() { path.push_str(&length(if nth % 2 == 0 { *n } else { -n })); path.push(' '); }
            path.push_str(sign);
            path.push('\n');
        }
        let mut covers = |out: &mut String, tint: &Tint| if tint.there != there { there = tint.there; clear.insert(there); out.push_str(&format!("/T{there} gs\n")); };
        if let Some(line) = &part.line {
            let thick = |part: u8| length((i64::from(line.thick) * i64::from(part)).min(i32::MAX.into()) as i32);
            let mut dash = String::new();
            for part in line.dashes() { if !dash.is_empty() { dash.push(' '); } dash.push_str(&thick(part)); }
            out.push_str(&format!("{}{} w {} J {} j 8 M [{dash}] 0 d\n", stroke(rgb(&line.tint)), thick(1), u8::from(line.round), u8::from(!line.sharp)));
        }
        if let Some(ground) = &part.ground { out.push_str(&fill(rgb(ground))); }
        match (&part.ground, &part.line) {
            (Some(ground), Some(line)) if ground.there == line.tint.there => { covers(&mut out, ground); out.push_str(&path); out.push_str("B*\n"); }
            (ground, line) => {
                if let Some(ground) = ground { covers(&mut out, ground); out.push_str(&path); out.push_str("f*\n"); }
                if let Some(line) = line { covers(&mut out, &line.tint); out.push_str(&path); out.push_str("S\n"); }
            }
        }
    }
    out
}
