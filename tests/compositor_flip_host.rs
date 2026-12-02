//! Host tests of the compositor's flip bookkeeping (compositor/src/flip.rs, display.wit 1.6, 100004-KRN-0323): the
//! buffer drawn next is never the one shown nor one handed over; each buffer is drawn with what changed since it was
//! last drawn, so a model of the buffers always matches the frame once drawn; and an offer fits the screen and region.
#[path = "../compositor/src/flip.rs"]
mod flip;
use flip::{fits, Book, NONE};

const W: usize = 8;
const H: usize = 6;

// The buffers as pixels, drawn from `frame` by what the book says, as the compositor does.
struct Model { book: Book, damage: Vec<[u32; 2]>, buffers: Vec<[u32; W * H]> }

impl Model {
    fn new(count: usize) -> Model {
        let mut damage = vec![NONE; count * H];
        let book = Book::new(count, W, H, &mut damage);
        Model { book, damage, buffers: vec![[0; W * H]; count] }
    }
    // The frame changes in rows `rows`, columns x0..=x1, to `value`.
    fn change(&mut self, frame: &mut [u32; W * H], rows: core::ops::Range<usize>, (x0, x1): (u32, u32), value: u32) {
        for y in rows.clone() { for x in x0..=x1 { frame[y * W + x as usize] = value; } }
        self.book.add(&mut self.damage, |y| if rows.contains(&y) { [x0, x1] } else { NONE });
    }
    // The driver's next-frame: the buffer drawn and handed over, or None when there is nothing to draw.
    fn next(&mut self, frame: &[u32; W * H], shown: usize) -> Option<usize> {
        assert!(self.book.shown(shown));
        let b = self.book.next()?;
        if !self.book.pending() { return None; }
        assert_ne!(b, self.book.shown, "never the buffer the DE scans");
        for (y, &[first, last]) in self.book.damage_of(&self.damage, b).iter().enumerate() {
            if first > last { continue; }
            for x in first..=last { self.buffers[b][y * W + x as usize] = frame[y * W + x as usize]; }
        }
        self.book.drawn(&mut self.damage, b);
        Some(b)
    }
}

#[test]
fn every_buffer_drawn_shows_the_frame_and_never_the_shown_one() {
    for count in 2..=flip::BUFFERS_MAX {
        let mut m = Model::new(count);
        let mut frame = [0u32; W * H];
        // Buffer 0 is the GOP's and holds the frame; the region's start blank and are drawn whole the first time.
        let mut shown = 0;
        for step in 0..40u32 {
            let rows = (step as usize % H)..(step as usize % H + 1 + step as usize % 3).min(H);
            m.change(&mut frame, rows, (step % W as u32, (step % W as u32 + 2).min(W as u32 - 1)), step + 1);
            let b = m.next(&frame, shown).expect("a change gives a frame");
            assert_eq!(m.buffers[b], frame, "buffer {} of {} at step {}", b, count, step);
            shown = b; // the driver flips to it
        }
        // Nothing changed: no frame, and nothing is handed over.
        assert_eq!(m.next(&frame, shown), None);
        assert_eq!(m.book.handed, None);
    }
}

#[test]
fn a_flip_not_made_releases_the_buffer_handed_over() {
    let mut m = Model::new(2);
    let mut frame = [0u32; W * H];
    m.change(&mut frame, 0..2, (0, 3), 7);
    assert_eq!(m.next(&frame, 0), Some(1));
    // The driver could not flip and says 0 is still scanned: buffer 1 is free again and drawn with what changed since.
    m.change(&mut frame, 3..4, (1, 1), 9);
    assert_eq!(m.next(&frame, 0), Some(1));
    assert_eq!(m.buffers[1], frame);
    // A buffer past the count is refused.
    assert!(!m.book.shown(2));
}

#[test]
fn the_marks_corner_is_drawn_in_each_buffer() {
    let mut m = Model::new(3);
    let frame = [0u32; W * H];
    // Nothing changed since the start: buffer 0 holds the frame, so nothing is drawn.
    assert_eq!(m.next(&frame, 0), None);
    // A mark comes: its corner is damage in every buffer, the region's still whole as they were never drawn.
    m.book.add_box(&mut m.damage, (5, 0, 7, 1));
    assert!(m.book.pending());
    assert_eq!((m.damage[0], m.damage[1], m.damage[2]), ([5, 7], [5, 7], NONE));
    assert_eq!(m.damage[2 * H], [0, W as u32 - 1]);
    assert_eq!(m.next(&frame, 0), Some(1));
    assert_eq!(m.buffers[1], frame);
}

#[test]
fn an_offer_fits_the_first_screen_and_the_region() {
    let (screen, frame) = ((2560, 1440, 2560), 2560 * 1440 * 4);
    assert!(fits(2, 2560, 1440, 2560 * 4, screen, 29_491_200));
    assert!(fits(1, 2560, 1440, 2560 * 4, screen, frame));
    assert!(!fits(2, 2560, 1440, 2560 * 4, screen, 29_491_199), "two frames do not fit one byte short");
    assert!(!fits(0, 2560, 1440, 2560 * 4, screen, 29_491_200), "no buffer");
    assert!(!fits(4, 2560, 1440, 2560 * 4, screen, 4 * frame), "past BUFFERS_MAX with the GOP's");
    assert!(!fits(1, 1920, 1080, 1920 * 4, screen, frame), "another shape");
    assert!(!fits(1, 2560, 1440, 2600 * 4, screen, 2 * frame), "another stride");
}
