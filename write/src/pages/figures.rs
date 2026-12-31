//! The words in what is drawn (000-APP-0407), laid as those of a box are: they are a box of a document that figures have of their own.
//! Where the fonts here need more room than those the file means, they are made smaller until their shape has all of them. No system
//! calls: tested on the host by tests/write_figures.rs.
use super::flow::{self, Piece, Place};
use super::table;
use super::*;
use crate::figure::{Figure, Inside, Words};
use crate::walls::{High, Stand, Walls, HIGH};
use alloc::rc::Rc;
use alloc::vec::Vec;
use mind::faces::Fonts;

/// Hundredths of their own size that words may have.
const SIZES: [u16; 6] = [100, 90, 80, 70, 60, 50];
/// So much higher than its shape a box may be.
const NEAR: i32 = POINT;

/// `nth`: which of what stands in the figure it is; `part`: hundredths of its own size; `x` and `y`: how far its corner is from that of
/// the words' place, in lengths of its own; `far`: how far it goes beyond that place.
#[derive(Clone)]
pub struct Laid { pub nth: usize, pub piece: Rc<Piece>, pub part: u16, pub x: i32, pub y: i32, pub far: [i32; 2] }

/// The words of a figure on the page that is set.
pub fn laid(set: &Setting, figure: &Figure, fonts: &mut Fonts) -> Vec<Laid> {
    figure.inner.iter().enumerate().filter_map(|(nth, one)| if let Inside::Words(words) = &one.what { one_of(set, nth, words, fonts) } else { None }).collect()
}

fn one_of(set: &Setting, nth: usize, words: &Words, fonts: &mut Fonts) -> Option<Laid> {
    let own = Setting { shows: set.shows, ..set.inner(&words.of)?.clone() };
    let (Some(Thing::Box(one)), Some(called)) = (own.document.get(words.id), own.boxes.get(&words.id)) else { return None };
    let [.., mut wide, high] = words.place;
    let mut across = Align::Own;
    if words.long {
        let place = Place { range: called.range.clone(), depth: 1, x: 0, wide: crate::figure::FAR, small: false, align: Align::Own };
        let [_, right, _, left] = one.walls.room.map(|room| long(room.into()));
        wide = wide.max(flow::widths(&own, &place, fonts).1 + left + right + POINT);
        across = own.document.paragraphs[called.range.start].align;
    }
    let mut last = None;
    for part in SIZES {
        let of = |n: i32| (i64::from(n) * 100 / i64::from(part)) as i32;
        let tenths = (i64::from(of(high)) * 2540 / (i64::from(POINT) * 720)).clamp((*HIGH.start()).into(), (*HIGH.end()).into()) as u16;
        let mut piece = table::boxed(&own, called.range.clone(), &Walls { high: High::Exact(tenths), ..one.walls }, of(wide), fonts);
        table::held(&mut piece, of(high) + NEAR);
        let over = piece.high - of(high);
        let y = if over <= NEAR { 0 } else { match one.walls.stand { Stand::Top => 0, Stand::Middle => -over / 2, Stand::Bottom => -over } };
        let x = match across { Align::Centre => of(words.place[2] - wide) / 2, Align::Right => of(words.place[2] - wide), _ => 0 };
        let beyond = |at: i32, long: i32, room: i32| (-at).max(at + long - room).max(0);
        last = Some(Laid { nth, part, x, y, far: [beyond(x, of(wide), of(words.place[2])), beyond(y, piece.high, of(high))], piece: Rc::new(piece) });
        if over <= NEAR { break; }
    }
    last
}
