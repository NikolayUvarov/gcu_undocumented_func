//! A text's runs as looks within one another, as HTML and Markdown write them (258-APP-0338).
use crate::doc::*;
use crate::styles::Font;
use alloc::vec::Vec;
use core::ops::Range;

/// One look, or a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer { Link(Id), /** What was done to them. */ Change(Id), Mark(Marks), Colour([u8; 3]), Behind([u8; 3]), Font(Font), Size(u16), /** How far apart they are. */ Apart(i16) }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step { Open(Layer), Close(Layer), Words(Range<usize>, Look) }

/// The kinds of looks, `CODE` apart, which is said of the words themselves.
const KINDS: usize = 7 + MARKS.len();
const MARKS: [Marks; 8] = [STRUCK, STRONG, EMPHASIS, UNDERLINE, RAISED, LOWERED, CAPITALS, SMALL];

fn layer(look: &Look, kind: usize) -> Option<Layer> {
    match kind {
        0 => (look.link != 0).then_some(Layer::Link(look.link)),
        1 => (look.change != 0).then_some(Layer::Change(look.change)),
        2 => look.colour.map(Layer::Colour),
        3 => look.behind.map(Layer::Behind),
        4 => look.font.map(Layer::Font),
        5 => look.size.map(Layer::Size),
        6 => look.apart.map(Layer::Apart),
        _ => (look.marks & MARKS[kind - 7] != 0).then_some(Layer::Mark(MARKS[kind - 7])),
    }
}

/// The steps that write a text: a look that lasts longer is opened first, and no look but the outer ones is cut by a link.
pub fn steps(rich: &Rich) -> Vec<Step> {
    let runs: Vec<(Range<usize>, Look)> = rich.spans().collect();
    // The run each look lasts to, for each run.
    let mut lasts = alloc::vec![[0usize; KINDS]; runs.len()];
    for nth in (0..runs.len()).rev() {
        for kind in 0..KINDS {
            let here = layer(&runs[nth].1, kind);
            lasts[nth][kind] = if here.is_some() && runs.get(nth + 1).is_some_and(|next| layer(&next.1, kind) == here) { lasts[nth + 1][kind] } else { nth + 1 };
        }
    }
    let mut steps = Vec::new();
    let mut open: Vec<(usize, Layer)> = Vec::new();
    for (nth, (range, look)) in runs.iter().enumerate() {
        let begins = layer(look, 0).filter(|link| !open.contains(&(0, *link)));
        let kept = open.iter().take_while(|(kind, of)| layer(look, *kind) == Some(*of) && !(begins.is_some() && lasts[nth][*kind] < lasts[nth][0])).count();
        while open.len() > kept { if let Some((_, of)) = open.pop() { steps.push(Step::Close(of)); } }
        let mut more: Vec<usize> = (0..KINDS).filter(|&kind| layer(look, kind).is_some_and(|of| !open.contains(&(kind, of)))).collect();
        more.sort_by_key(|&kind| (core::cmp::Reverse(lasts[nth][kind]), kind));
        for kind in more { if let Some(of) = layer(look, kind) { open.push((kind, of)); steps.push(Step::Open(of)); } }
        steps.push(Step::Words(range.clone(), *look));
    }
    while let Some((_, of)) = open.pop() { steps.push(Step::Close(of)); }
    steps
}

/// The steps with no space beside the signs of a look that is told by signs: a space there would hide them.
pub fn parted(rich: &Rich, steps: Vec<Step>) -> Vec<Step> {
    let signed = |step: &Step| matches!(step, Step::Open(Layer::Mark(STRONG | EMPHASIS | STRUCK)) | Step::Close(Layer::Mark(STRONG | EMPHASIS | STRUCK)));
    let mut out: Vec<Step> = Vec::with_capacity(steps.len());
    // A space that waits for the signs after it to end.
    let mut waits: Option<Step> = None;
    for step in steps {
        let closes = signed(&step) && matches!(step, Step::Close(_));
        if !closes { if let Some(space) = waits.take() { out.push(space); } }
        match step {
            Step::Words(range, look) if look.marks & CODE == 0 && look.object == 0 => {
                let text = &rich.text[range.clone()];
                let from = range.start + (text.len() - text.trim_start().len());
                let to = (range.start + text.trim_end().len()).max(from);
                let opens = out.iter().rev().take_while(|step| signed(step) && matches!(step, Step::Open(_))).count();
                if from == range.end && opens == 0 { waits = Some(Step::Words(range, look)); continue; }
                if from > range.start {
                    out.insert(out.len() - opens, Step::Words(range.start..from, look));
                }
                if from < to { out.push(Step::Words(from..to, look)); }
                if to < range.end { waits = Some(Step::Words(to..range.end, look)); }
            }
            Step::Close(layer) if out.last() == Some(&Step::Open(layer)) => { out.pop(); }
            step => out.push(step),
        }
    }
    out.extend(waits);
    out
}
