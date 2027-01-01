//! What a user does to a document, made of dice, for the host tests of `write` (tests/write_host.rs, write_desk_host.rs).
use crate::containers::List;
use crate::doc::*;
use crate::editing::{Done, Editor, Place};
use crate::ends::{Ends, Stands};
use crate::paper::Paper;
use crate::random::{remark, Dice};
use crate::sheets::For;
use crate::tables::Cells;

pub fn types(editor: &mut Editor, text: &str) -> Done { for c in text.chars() { if c == '\n' { editor.enter()?; } else { editor.typed(c)?; } } Ok(()) }

pub fn acts(dice: &mut Dice, e: &mut Editor, clip: &mut Option<Document>) -> &'static str {
    if dice.roll(3) == 0 { let paragraph = dice.roll(e.document.paragraphs.len()); let at = dice.roll(e.document.paragraphs[paragraph].text().len() + 1); let select = dice.roll(2) == 0; e.go(Place { paragraph, at }, select); }
    let _ = match dice.roll(48) {
        0..=4 => { let _ = types(e, dice.one(&["word", " ", "- ", "# ", "1. ", "> ", "[ ] ", "[x] ", "a\nb", "---\n", "```\n", "\n"])); return "type"; }
        5 | 6 => { let _ = e.enter(); return "enter"; }
        7 => { let _ = e.another(); return "another"; }
        8 => { let _ = e.line_end(); return "line end"; }
        9..=12 => { let _ = e.erase(true, dice.roll(3) == 0); return "backspace"; }
        13 | 14 => { let _ = e.erase(false, dice.roll(3) == 0); return "delete"; }
        15 => { let _ = e.mark(*dice.one(&[STRONG, EMPHASIS, CODE, STRUCK, UNDERLINE, RAISED, LOWERED, CAPITALS, SMALL])); return "mark"; }
        16 => { let _ = e.looks(|look| look.colour = Some([1, 2, 3])); return "colour"; }
        17 => { let _ = e.kind(*dice.one(&[Kind::Body, Kind::Title, Kind::Heading(2)])); return "kind"; }
        18 => { let _ = e.code(); return "code"; }
        19 => { let _ = e.align(*dice.one(&[Align::Own, Align::Centre])); return "align"; }
        20 => { let _ = e.page(); return "page"; }
        21 => { if dice.roll(3) == 0 { let _ = e.contents(1 + dice.roll(6) as u8); return "contents"; } if dice.roll(2) == 0 { let _ = e.caption(*dice.one(&["Figure", "Table", "figure"]), *dice.one(&["", "words"]), dice.roll(2) == 0); return "caption"; } let _ = e.rule(); return "rule"; }
        22..=24 => { let _ = e.list(*dice.one(&[List::Bullets, List::Numbers, List::Boxes])); return "list"; }
        25 | 26 => { let _ = e.indent(false); return "indent"; }
        27 => { let _ = e.indent(true); return "outdent"; }
        28 => { let _ = e.quote(); return "quote"; }
        29 => { let _ = e.tick(); return "tick"; }
        30 => match dice.roll(6) {
            0 | 1 => { let _ = e.note(); return "note"; }
            2 | 3 => { let one = crate::random::one_box(dice); let _ = e.put_box(one); return "box"; }
            4 => { let one = crate::random::one_box(dice); let _ = e.set_box(one); return "other box"; }
            _ => { let _ = e.drop_box(); return "box out"; }
        },
        31 => { e.follow_note(); return "follow"; }
        32 => { let _ = e.insert_table(1 + dice.roll(3), 1 + dice.roll(3), dice.roll(2) == 0); return "table"; }
        33 | 34 => { let what = *dice.one(&[Cells::Above, Cells::Below, Cells::Before, Cells::After, Cells::RowsOut, Cells::ColumnsOut, Cells::Out, Cells::Join, Cells::Part, Cells::Head]); let _ = e.change_table(what); return ["above", "below", "before", "after", "rows out", "columns out", "table out", "join", "part", "head"][what as usize]; }
        35 => { let _ = e.align_columns(Align::Right); return "columns"; }
        36 => { e.next_cell(dice.roll(2) == 0); return "next cell"; }
        37 => if let Some(taken) = e.taken() { *clip = Some(taken); return "copy"; },
        38 => if let Some(clip) = clip { let _ = e.paste(clip); return "paste"; },
        39 | 40 => { let _ = e.comment(remark(dice)); return "comment"; }
        41 | 42 => if let Some((id, ..)) = e.comment_beside(None, dice.roll(2) == 0) {
            match dice.roll(5) {
                0 => { e.uncomment((dice.roll(4) > 0).then_some(id)); return "comment out"; }
                1 | 2 => { let _ = e.answer(id, remark(dice)); return "answer"; }
                3 => { let (nth, by) = (dice.roll(2), remark(dice)); let _ = e.reword(id, nth, &by.words, &by.when); return "other words"; }
                _ => { let done = !e.document.comments[&id].done; let _ = e.settle(id, done); return "settle"; }
            }
        },
        43 if dice.roll(2) == 0 => { let styles = if dice.roll(4) == 0 { Default::default() } else { crate::random::looked(dice.roll(1 << 20) as u64) }; if e.document.styles != styles { let _ = e.restyled(styles); return "styles"; } }
        43 => { let paper = Paper { wide: 900 + dice.roll(300) as u16, high: 500 + dice.roll(300) as u16, margins: [dice.roll(100) as u16; 4], ends: crate::paper::ENDS }; if e.document.paper != paper { let _ = e.papered(paper, *dice.one(&[For::All, For::Part(0), For::Part(1), For::Rest, For::Rest, For::Selected])); return "paper"; } }
        44 if dice.roll(2) == 0 => { let _ = e.tab(dice.roll(4) == 0); return "tab"; }
        44 => {
            let stops = if dice.roll(3) == 0 { None } else { crate::random::stopped(dice) };
            let _ = if dice.roll(2) == 0 { e.tabs(Some(stops), None) } else { let was = e.here().stops.as_ref().and_then(|own| own.first().copied()); e.stop(was, stops.and_then(|own| own.last().copied())) };
            return "stops";
        }
        45 => {
            let number = Some(1 + dice.roll(4) as u32).filter(|page| *page < 4);
            let on = |e: &Editor, foot: bool| Ends::new(&e.document).on(&Stands { section: 0, first: number == Some(1), number }, foot);
            if dice.roll(2) == 0 { let foot = dice.roll(2) == 0; let own = on(e, foot); let _ = e.head(own, foot); return "head"; }
            let own = on(e, true);
            let _ = e.counted(*dice.one(&[Count::Page, Count::Pages]), own);
            return "number";
        }
        46 => {
            let paper = Paper { ends: if dice.roll(3) == 0 { [dice.roll(100) as u16, dice.roll(100) as u16] } else { e.document.paper.ends }, ..e.document.paper };
            let _ = e.heads([dice.roll(2) == 0, dice.roll(2) == 0], paper);
            return "heads";
        }
        _ => { if dice.roll(2) == 0 { let _ = e.set_link("/u", ""); } else { let _ = e.set_image(Thing::Image { from: "p".into(), words: "w".into(), title: String::new(), width: 0, site: None, pose: Default::default() }); } return "link"; }
    };
    "nothing"
}
