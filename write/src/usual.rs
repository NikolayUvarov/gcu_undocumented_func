//! What most words of a kind look like becomes the kind's look (258-APP-0357): files of other programs say the letters and the
//! size of each run of words again, which would be braces around every line of a Markdown text.
use crate::doc::*;
use crate::styles::{sort, Font, Styles, BODY, SORTS};
use alloc::collections::BTreeMap;

/// Whether a paragraph stands in a note, where letters are smaller.
pub fn noted(paragraph: &Paragraph) -> bool { paragraph.within.iter().any(|frame| matches!(frame, Frame::Note(_))) }

/// The size of a paragraph's letters if nothing is said of them, in 20ths of a point.
pub fn size(styles: &Styles, paragraph: &Paragraph) -> u16 { let size = styles.of(sort(paragraph)).size; if noted(paragraph) { size * 9 / 11 } else { size } }

/// What a paragraph's kind has anyway is not said of its words.
pub fn bare(styles: &Styles, paragraph: &mut Paragraph) {
    if paragraph.rich.runs.iter().all(|run| (run.look.font, run.look.size) == (None, None)) { return; }
    let (font, size) = (styles.of(sort(paragraph)).font, size(styles, paragraph));
    for Run { look, .. } in &mut paragraph.rich.runs {
        let code = look.marks & CODE != 0 && look.object == 0;
        look.font = look.font.filter(|own| !code && *own != Font::Mono && *own != font);
        // Code is smaller than the words around it, if its size is not said.
        look.size = look.size.filter(|own| *own != if code { size * 7 / 8 } else { size });
    }
}

#[derive(Clone, Default)]
struct Count { there: bool, all: usize, fonts: [usize; 3], sizes: BTreeMap<u16, usize> }

/// The kinds as more than half of their words look, which say then only what they have beside that. Notes and code follow their kind.
pub fn led(was: &Styles, paragraphs: &mut [Paragraph]) -> Styles {
    let words = |look: &Look| look.marks & CODE == 0 && look.object == 0;
    if !paragraphs.iter().any(|p| p.rich.runs.iter().any(|run| words(&run.look) && (run.look.font, run.look.size) != (None, None))) { return *was; }
    let mut counts: [Count; SORTS.len()] = core::array::from_fn(|_| Count::default());
    for paragraph in paragraphs.iter().filter(|p| !noted(p)) {
        let (count, usual) = (&mut counts[sort(paragraph)], was.of(sort(paragraph)));
        count.there = true;
        if paragraph.raw() { continue; }
        for (range, look) in paragraph.rich.spans().filter(|(_, look)| words(look)) {
            count.all += range.len();
            count.fonts[look.font.unwrap_or(usual.font) as usize] += range.len();
            *count.sizes.entry(look.size.unwrap_or(usual.size)).or_default() += range.len();
        }
    }
    let looks: [_; SORTS.len()] = core::array::from_fn(|nth| {
        let (count, usual) = (&counts[nth], was.of(nth));
        let font = [Font::Serif, Font::Sans].into_iter().find(|font| count.fonts[*font as usize] * 2 > count.all).filter(|_| usual.font != Font::Mono);
        (font.unwrap_or(usual.font), count.sizes.iter().find(|(_, many)| **many * 2 > count.all).map_or(usual.size, |(size, _)| *size))
    });
    let mut now = *was;
    for nth in (0..SORTS.len()).filter(|&nth| nth == BODY || counts[nth].there) {
        let ((font, size), says) = (looks[nth], &mut now.all[nth]);
        // One that has what the body has goes on doing so, if that is the same.
        if nth == BODY || says.font.is_some() || font != looks[BODY].0 { says.font = Some(font); }
        if nth == BODY || says.size.is_some() || size != looks[BODY].1 { says.size = Some(size); }
    }
    for paragraph in paragraphs.iter_mut().filter(|p| !p.raw() && !noted(p)) {
        let ((font, size), usual) = (looks[sort(paragraph)], was.of(sort(paragraph)));
        for run in paragraph.rich.runs.iter_mut().filter(|run| words(&run.look)) {
            if usual.font != Font::Mono { run.look.font = Some(run.look.font.unwrap_or(usual.font)).filter(|own| *own != font); }
            run.look.size = Some(run.look.size.unwrap_or(usual.size)).filter(|own| *own != size);
        }
    }
    now
}
