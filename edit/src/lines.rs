//! The editor's work on whole lines (257-APP-0307): their indentation and comments, their order, joined and repeated ones,
//! and the pairs of brackets that what is typed after them goes by.
use crate::buffer::{decode, Buffer, Next, Refused, Spot};
use crate::cursors::Put;
use crate::document::{is_word, Changed, Document, FAR};
use crate::settings::Indent;
use crate::tui::syntax::Kind;
use alloc::vec::Vec;
use core::cmp::Ordering;

/// As much of a text tells what it is indented with.
const SAMPLE: usize = 64 << 10;
/// The lines above a closing bracket that is typed in which its pair is looked for.
const ABOVE: usize = 20_000;
const SPACES: &str = "        ";

fn blank(b: u8) -> bool { b == b' ' || b == b'\t' }
/// How many bytes of `line` are its indentation.
fn indentation(line: &[u8]) -> usize { line.iter().take_while(|&&b| blank(b)).count() }
fn quoted(kind: Kind) -> bool { matches!(kind, Kind::String | Kind::Comment) }
/// The bracket that goes with `b`, and whether it comes after it.
fn other(b: u8) -> Option<(u8, bool)> {
    Some(match b { b'(' => (b')', true), b'[' => (b']', true), b'{' => (b'}', true), b')' => (b'(', false), b']' => (b'[', false), b'}' => (b'{', false), _ => return None })
}

// The next thing to compare in a line: a number, or a letter with е and ё beside each other; and the bytes it takes.
fn part(line: &[u8]) -> (usize, (u32, u32), &[u8]) {
    let digits = line.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 { return (digits, ('0' as u32, 0), &line[line[..digits].iter().take_while(|&&b| b == b'0').count()..digits]); }
    if line[0].is_ascii() { return (1, (line[0].to_ascii_lowercase() as u32, 0), &[]); }
    let (c, n) = decode(line, 0);
    let c = c.to_lowercase().next().unwrap_or(c);
    (n, if c == 'ё' { ('е' as u32, 1) } else { (c as u32, 0) }, &[])
}
/// The order of two lines: by letters whatever their case, numbers by their value; what is equal so, by its bytes.
pub fn order(one: &[u8], two: &[u8]) -> Ordering {
    // What both begin with is passed over, as far as the number or the letter in which they part.
    let mut same = one.iter().zip(two).take_while(|(a, b)| a == b).count();
    while same > 0 && (one[same - 1].is_ascii_digit() || [one, two].iter().any(|line| line.get(same).is_some_and(|b| b & 0xC0 == 0x80))) { same -= 1; }
    let (mut a, mut b) = (&one[same..], &two[same..]);
    while !a.is_empty() && !b.is_empty() {
        let ((n, letter, number), (m, letter2, number2)) = (part(a), part(b));
        let by = letter.cmp(&letter2).then(number.len().cmp(&number2.len())).then(number.cmp(number2));
        if by != Ordering::Equal { return by; }
        (a, b) = (&a[n..], &b[m..]);
    }
    a.len().cmp(&b.len()).then_with(|| one.cmp(two))
}

impl Document {
    // The lines one selection is in, or the cursor's; one at whose start the selection ends is not in it.
    fn rows_of(&self, spot: &Spot) -> (usize, usize) {
        let (start, end) = spot.range();
        let (first, last) = (self.buffer.line_of(start), self.buffer.line_of(end));
        (first, if last > first && end == self.buffer.line_start(last) { last - 1 } else { last })
    }
    /// The lines of every selection or cursor, those beside each other taken together, from the first on.
    pub fn runs(&self) -> Vec<(usize, usize)> {
        let mut rows: Vec<(usize, usize)> = self.spots().iter().map(|spot| self.rows_of(spot)).collect();
        rows.sort_unstable();
        rows.dedup_by(|next, last| { let beside = next.0 <= last.1 + 1; if beside { last.1 = last.1.max(next.1); } beside });
        rows
    }
    /// From the first of them to the last.
    pub fn rows(&self) -> (usize, usize) { let runs = self.runs(); (runs[0].0, runs[runs.len() - 1].1) }
    /// Whether more than one line is selected at a cursor.
    pub fn over_lines(&self) -> bool { self.spots().iter().any(|spot| { let (start, end) = spot.range(); self.buffer.line_of(start) != self.buffer.line_of(end) }) }
    /// The lines selected, or all of them, but not the empty one after the last line end.
    pub fn rows_or_all(&self) -> (usize, usize) {
        if self.several() || self.selection().is_some() { return self.rows(); }
        (0, self.last())
    }
    // The last line that holds something, or is the only one.
    fn last(&self) -> usize {
        let last = self.buffer.line_count() - 1;
        if last > 0 && self.buffer.line_start(last) == self.buffer.len() { last - 1 } else { last }
    }
    /// The byte offset after `line` with its ending.
    fn after(&self, line: usize) -> usize { if line + 1 < self.buffer.line_count() { self.buffer.line_start(line + 1) } else { self.buffer.len() } }
    fn whole(&self, line: usize) -> Vec<u8> { self.buffer.bytes(self.buffer.line_start(line), self.buffer.line_end(line)) }

    /// What the text is indented with: a tab, or as many spaces as most often lie between a line and the next. A text with no
    /// indentation yet: what the settings say, at first four spaces in a language that is indented, else a tab.
    pub fn unit(&self) -> &'static str {
        let text = self.buffer.bytes(0, SAMPLE.min(self.buffer.len()));
        let (mut tabs, mut spaces, mut before, mut steps) = (0, 0, 0usize, [0; 9]);
        for line in text.split(|&b| b == b'\n') {
            let indented = indentation(line);
            if line[indented..].is_empty() || line[indented..] == *b"\r" { continue; }
            if line[0] == b'\t' { tabs += 1; continue; }
            let step = indented.abs_diff(before);
            if indented > 1 { spaces += 1; }
            if (2..=8).contains(&step) { steps[step] += 1; }
            before = indented;
        }
        if tabs > 0 && tabs >= spaces { return "\t"; }
        // Of steps as frequent the usual ones first.
        let most = [7, 6, 5, 3, 8, 2, 4].into_iter().max_by_key(|&step| steps[step]);
        match most.filter(|&step| steps[step] > 0) {
            Some(step) => &SPACES[..step],
            None => match self.indent {
                Indent::Spaces(step) => &SPACES[..step.min(SPACES.len())],
                Indent::Language if spaces > 0 || self.syntax.is_some_and(|language| !language.opens().is_empty()) => &SPACES[..4],
                Indent::Tab if spaces > 0 => &SPACES[..4],
                Indent::Language | Indent::Tab => "\t",
            },
        }
    }

    // Puts what `next` gives in place of the places it names, one after another; the cursors and the other ends of their
    // selections stay where they are in the text. Returns how many there were.
    fn placed(&mut self, next: Next) -> Result<usize, Refused> {
        self.writable()?;
        let before = self.spots();
        // What is put in where a cursor stands goes before it.
        let mut past = alloc::vec![0; before.len()];
        let others = self.buffer.marks.len();
        self.buffer.marks.extend(before.iter().flat_map(|spot| [spot.cursor, spot.anchor.unwrap_or(spot.cursor)]));
        let placed = self.buffer.replace_all(&mut |text, out| {
            let place = next(text, out)?;
            for (spot, past) in before.iter().zip(&mut past) { if place == Some((spot.cursor, spot.cursor)) && spot.range().0 == spot.range().1 { *past = out.len(); } }
            Ok(place)
        });
        let marks = self.buffer.marks.split_off(others);
        if *placed.as_ref().map_err(|&why| why)? == 0 { return placed; }
        let after: Vec<Spot> = before.iter().zip(marks.chunks_exact(2)).zip(past).map(|((spot, mark), past)| Spot { cursor: mark[0] + past, anchor: spot.anchor.map(|_| mark[1] + past), goal: None }).collect();
        self.stood(before, after);
        placed
    }

    /// Puts one step of indentation before the lines selected (not before empty ones), or takes one away.
    pub fn indent(&mut self, more: bool, tab: usize) -> Changed {
        let (first, last) = self.rows();
        let unit = self.unit();
        let width = if unit == "\t" { tab } else { unit.len() };
        let mut lines = self.runs().into_iter().flat_map(|(first, last)| first..=last);
        self.placed(&mut |text, out| Ok(lines.by_ref().find_map(|line| {
            let start = text.line_start(line);
            if more { return (first == last || start < text.line_end(line)).then(|| { out.extend_from_slice(unit.as_bytes()); (start, start) }); }
            let mut head = [0; 8];
            let got = text.read(start, &mut head);
            let head = &head[..got.min(width)];
            let gone = if head.first() == Some(&b'\t') { 1 } else { head.iter().take_while(|&&b| b == b' ').count() };
            (gone > 0).then_some((start, start + gone))
        }))).map(drop)
    }

    /// Makes comments of the lines selected, or if they all are, lines again; false where the language has no comment that
    /// goes to the end of its line.
    pub fn comment(&mut self) -> Result<bool, Refused> {
        self.writable()?;
        let Some(mark) = self.syntax.and_then(|language| language.comment_mark()).map(str::as_bytes) else { return Ok(false) };
        let lines: Vec<(usize, Vec<u8>)> = self.runs().into_iter().flat_map(|(first, last)| first..=last).map(|line| (self.buffer.line_start(line), self.whole(line))).collect();
        let empty = |line: &[u8]| indentation(line) == line.len();
        let all_empty = lines.iter().all(|(_, line)| empty(line));
        let lines: Vec<&(usize, Vec<u8>)> = lines.iter().filter(|(_, line)| all_empty || !empty(line)).collect();
        // `///`, `//!` and `#!` are not comments to be taken away.
        let commented = |line: &[u8]| { let rest = &line[indentation(line)..]; rest.starts_with(mark) && rest.get(mark.len()).is_none_or(|&b| b != b'!' && Some(&b) != mark.last()) };
        let mut places = Vec::new();
        let away = lines.iter().all(|(_, line)| commented(line));
        if away {
            for (start, line) in lines {
                let at = indentation(line);
                let gone = mark.len() + (line.get(at + mark.len()) == Some(&b' ')) as usize;
                places.push((start + at, start + at + gone));
            }
        } else {
            // All at one column: after the indentation they have in common.
            let head = lines.iter().map(|(_, line)| &line[..indentation(line)]).reduce(|one, two| &one[..one.iter().zip(two).take_while(|(a, b)| a == b).count()]).map_or(0, |head| head.len());
            places.extend(lines.iter().map(|(start, _)| (start + head, start + head)));
        }
        let mut places = places.into_iter();
        self.placed(&mut |_, out| Ok(places.next().inspect(|_| if !away { out.extend_from_slice(mark); out.push(b' '); })))?;
        Ok(true)
    }

    // The lines `first..=last` in this `order`, which may leave some out and have some twice; each keeps its ending, but the
    // text's last line has none. What stood in a line stays there, in the last of its copies.
    fn arrange(&mut self, first: usize, last: usize, order: &[u32]) -> Changed {
        let (from, to) = (self.buffer.line_start(first), self.after(last));
        let text = self.buffer.taken(from, to)?;
        let lines = cut(&text, last + 1 - first)?;
        let open = last + 1 == self.buffer.line_count();
        let usual = self.line_ending().as_bytes();
        let mut new = Vec::new();
        let long: usize = order.iter().map(|&line| lines[line as usize].2 - lines[line as usize].0 + usual.len()).sum();
        let mut places = Vec::new();
        if new.try_reserve_exact(long).is_err() || places.try_reserve_exact(lines.len()).is_err() { return Err(Refused::NoMemory); }
        places.resize(lines.len(), usize::MAX);
        for (index, &line) in order.iter().enumerate() {
            let (start, end, next) = lines[line as usize];
            places[line as usize] = new.len();
            new.extend_from_slice(&text[start..end]);
            if !(open && index + 1 == order.len()) { new.extend_from_slice(if end < next { &text[end..next] } else { usual }); }
        }
        let moved = |at: usize| {
            if at < from || at > to || (at == to && !open) { return if at < from { at } else { at - to + from + new.len() }; }
            let line = lines.partition_point(|&(start, ..)| start <= at - from) - 1;
            // What stood in a line left out stands at the start of the one kept before it.
            match (0..=line).rev().find(|&line| places[line] != usize::MAX) {
                Some(kept) if kept == line => from + places[line] + (at - from - lines[line].0).min(lines[line].1 - lines[line].0),
                Some(kept) => from + places[kept],
                None => from,
            }
        };
        let before = self.spots();
        let after: Vec<Spot> = before.iter().map(|spot| Spot { cursor: moved(spot.cursor), anchor: spot.anchor.map(moved), goal: None }).collect();
        let marks = self.buffer.marks.iter().map(|&mark| moved(mark)).collect();
        self.buffer.replace(from, to, &new)?;
        self.buffer.marks = marks;
        self.stood(before, after);
        Ok(())
    }

    /// The lines selected twice; the cursor goes to the second ones.
    pub fn duplicate(&mut self) -> Changed {
        self.writable()?;
        let (first, last) = self.rows();
        let count = last + 1 - first;
        let mut order = numbers(2 * count)?;
        order.copy_within(..count, count);
        self.arrange(first, last, &order)
    }

    /// Changes places with the line above or below; nothing at the text's ends.
    pub fn shift(&mut self, down: bool) -> Changed {
        self.writable()?;
        let (first, last) = self.rows();
        if last > self.last() || (if down { last == self.last() } else { first == 0 }) { return Ok(()); }
        let (start, before) = (self.buffer.line_start(first), self.spots());
        let mut order = numbers(last + 2 - first)?;
        if down { order.rotate_right(1); self.arrange(first, last + 1, &order)?; } else { order.rotate_left(1); self.arrange(first - 1, last, &order)?; }
        // The selection goes with its lines, one that ends at the start of the next line too.
        let now = self.buffer.line_start(if down { first + 1 } else { first - 1 });
        let moved = |at: usize| (now + at - start).min(self.buffer.len());
        let after: Vec<Spot> = before.iter().map(|spot| Spot { cursor: moved(spot.cursor), anchor: spot.anchor.map(moved), goal: None }).collect();
        self.stood(before, after);
        Ok(())
    }

    /// Deletes the lines of every selection or cursor; one cursor is left for those beside each other, in its column.
    pub fn delete_lines(&mut self, tab: usize) -> Changed {
        self.writable()?;
        let (before, runs) = (self.spots(), self.runs());
        // The column of the first cursor in each run, and which run has the one that the screen follows.
        let runs: Vec<(usize, usize, usize)> = runs.into_iter().map(|(first, last)| {
            let own = before.iter().find(|spot| (first..=last).contains(&self.rows_of(spot).0)).map_or(0, |spot| self.column_of(spot.cursor, tab));
            (first, last, own)
        }).collect();
        let main = self.rows_of(&before[0]).0;
        // With the text's last line goes the line end before it, but for one that goes itself.
        let mut places: Vec<(usize, usize)> = Vec::new();
        for &(first, last, _) in &runs {
            let (from, to) = if last + 1 == self.buffer.line_count() && first > 0 { (self.buffer.line_end(first - 1), self.buffer.len()) } else { (self.buffer.line_start(first), self.after(last)) };
            if from < to { places.push((from, to)); }
        }
        if places.is_empty() { return Ok(()); }
        let mut next = places.iter();
        self.buffer.replace_all(&mut |_, _| Ok(next.next().copied()))?;
        let mut gone = 0;
        let mut after: Vec<Spot> = Vec::new();
        for (first, last, column) in runs {
            let spot = Spot::at(self.offset_at((first - gone).min(self.buffer.line_count() - 1), column, tab));
            if (first..=last).contains(&main) { after.insert(0, spot); } else { after.push(spot); }
            gone += last + 1 - first;
        }
        self.stood(before, after);
        Ok(())
    }

    /// Makes one line of those selected, or of the cursor's and the next: a space comes in place of each line end and the blanks
    /// around it, and nothing beside an empty line.
    pub fn join(&mut self) -> Changed {
        self.writable()?;
        let (first, mut last) = self.rows();
        if first == last { last = (last + 1).min(self.last()); }
        let mut line = first;
        self.placed(&mut |text, out| {
            if line >= last { return Ok(None); }
            let begin = text.line_start(line);
            let start = kept(text, begin, text.line_end(line));
            // An empty line between two others is one place with both its ends.
            let (end, right) = loop {
                line += 1;
                let (next, close) = (text.line_start(line), text.line_end(line));
                let end = blanks(text, next, close);
                if end < close || line == last { break (end, end < close); }
            };
            if start > begin && right { out.push(b' '); }
            Ok(Some((start, end)))
        }).map(drop)
    }

    /// Puts the lines selected, or all, in order (`order`), or in the opposite one; returns how many there are, or none if they
    /// were in that order.
    pub fn sort(&mut self, back: bool) -> Result<Option<usize>, Refused> {
        self.writable()?;
        let (first, last) = self.rows_or_all();
        let new = {
            let text = self.buffer.taken(self.buffer.line_start(first), self.after(last))?;
            let lines = cut(&text, last + 1 - first)?;
            let mut new = numbers(lines.len())?;
            new.sort_unstable_by(|&a, &b| {
                let line = |of: u32| { let (start, end, _) = lines[of as usize]; &text[start..end] };
                let by = order(line(a), line(b));
                (if back { by.reverse() } else { by }).then(a.cmp(&b))
            });
            new
        };
        if new.iter().enumerate().all(|(index, &line)| index == line as usize) { return Ok(None); }
        self.arrange(first, last, &new)?;
        Ok(Some(new.len()))
    }

    /// Leaves out those of the lines selected, or of all, that an earlier one repeats; empty lines stay. Returns how many went.
    pub fn unrepeat(&mut self) -> Result<usize, Refused> {
        self.writable()?;
        let (first, last) = self.rows_or_all();
        let new = {
            let text = self.buffer.taken(self.buffer.line_start(first), self.after(last))?;
            let lines = cut(&text, last + 1 - first)?;
            let line = |of: u32| { let (start, end, _) = lines[of as usize]; &text[start..end] };
            let mut new = numbers(lines.len())?;
            new.sort_unstable_by(|&a, &b| line(a).cmp(line(b)).then(a.cmp(&b)));
            let mut before = None;
            new.retain(|&of| { let same = before == Some(line(of)); before = Some(line(of)); !same || indentation(line(of)) == line(of).len() });
            new.sort_unstable();
            new
        };
        let gone = last + 1 - first - new.len();
        if gone > 0 { self.arrange(first, last, &new)?; }
        Ok(gone)
    }

    /// Takes the blanks away from the ends of the lines selected, or of all; returns from how many.
    pub fn trim(&mut self) -> Result<usize, Refused> {
        let (first, last) = self.rows_or_all();
        self.trim_lines(if self.several() { self.runs() } else { alloc::vec![(first, last)] })
    }
    /// What the settings ask for at a save: no blanks at the ends of the lines, and an end to the last one.
    pub(crate) fn tidy(&mut self, trim: bool, end: bool) -> Changed {
        if trim { self.trim_lines(alloc::vec![(0, self.buffer.line_count() - 1)])?; }
        let len = self.buffer.len();
        if !end || len == 0 || self.buffer.line_start(self.buffer.line_count() - 1) == len { return Ok(()); }
        let (mut ending, spots) = (Some(self.line_ending()), self.spots());
        self.placed(&mut |_, out| Ok(ending.take().map(|ending| { out.extend_from_slice(ending.as_bytes()); (len, len) })))?;
        // The cursor does not go to the new line.
        self.stood(spots.clone(), spots);
        Ok(())
    }
    fn trim_lines(&mut self, runs: Vec<(usize, usize)>) -> Result<usize, Refused> {
        self.writable()?;
        let mut lines = runs.into_iter().flat_map(|(first, last)| first..=last);
        self.placed(&mut |text, _| Ok(lines.by_ref().find_map(|line| {
            let (start, end) = (text.line_start(line), text.line_end(line));
            let kept = kept(text, start, end);
            (kept < end).then_some((kept, end))
        })))
    }

    /// Makes every line end CRLF, or LF if the first one is CRLF; returns whether that is what they are now, and how many are other
    /// than they were.
    pub fn turn_ends(&mut self) -> Result<(bool, usize), Refused> {
        let (crlf, mut lines) = (!self.buffer.crlf(), 0..self.buffer.line_count() - 1);
        let turned = self.placed(&mut |text, out| Ok(lines.by_ref().find_map(|line| {
            let end = text.line_start(line + 1) - 1;
            let after = end > 0 && text.byte(end - 1) == Some(b'\r');
            if after == crlf { return None; }
            if crlf { out.push(b'\r'); }
            Some((end - after as usize, end))
        })))?;
        Ok((crlf, turned))
    }

    /// Writes the selections, or the words at the cursors, in capital or in small letters; false without any.
    pub fn case(&mut self, capital: bool) -> Result<bool, Refused> {
        self.writable()?;
        if self.spots().iter().all(|spot| spot.range().0 == spot.range().1 && self.word_at(spot.cursor).is_none()) { return Ok(false); }
        // As far as it is written, and whether the last part is as long as it was.
        let (mut done, mut same) = (0, true);
        self.buffer.close_group();
        self.put_each(false, &mut |file, _| {
            let Some((start, end)) = file.selection().or_else(|| file.word()).filter(|&(_, end)| end > done) else {
                // Beside no word, or in one that the cursor before it had written.
                let at = file.cursor.max(done);
                return Put { range: (at, at), new: Vec::new(), back: Some(if same { at - file.cursor } else { 0 }) };
            };
            let start = start.max(done);
            let old = file.buffer.bytes(start, end);
            let new = cased(&old, capital);
            // In a word that was not selected the cursor stays where it was.
            (done, same) = (end, new.len() == old.len());
            let back = if file.selection().is_some() { None } else { Some(if same { end - file.cursor } else { 0 }) };
            Put { range: (start, end), new, back }
        })?;
        Ok(true)
    }
    /// The word the cursor is in or beside.
    pub fn word(&self) -> Option<(usize, usize)> { self.word_at(self.cursor) }
    fn word_at(&self, at: usize) -> Option<(usize, usize)> {
        let word = |at: usize| self.buffer.char_at(at).is_some_and(|(c, _)| is_word(c));
        let (mut start, mut end) = (at, at);
        while start > at.saturating_sub(FAR) && word(self.buffer.previous(start)) { start = self.buffer.previous(start); }
        while end < self.buffer.len().min(at + FAR) && word(end) { end = self.buffer.next(end); }
        (start < end).then_some((start, end))
    }

    /// The bracket the cursor is on, or just after.
    pub fn bracket(&self) -> Option<usize> {
        let bracket = |at: usize| self.buffer.byte(at).is_some_and(|b| other(b).is_some());
        if bracket(self.cursor) { return Some(self.cursor); }
        self.cursor.checked_sub(1).filter(|&at| bracket(at))
    }

    /// The bracket that goes with the one at `at`, looked for in the lines `from..=to`. Those in strings and comments go with
    /// each other only, as far as the language is known.
    pub fn pair(&mut self, at: usize, from: usize, to: usize) -> Option<usize> {
        let (own, line) = (self.buffer.byte(at)?, self.buffer.line_of(at));
        let (wanted, forward) = other(own)?;
        let own_kinds = self.kinds(line);
        let inside = quoted(own_kinds[at - self.buffer.line_start(line)]);
        self.search(own, wanted, inside, at, forward, if forward { to } else { from })
    }

    // The bracket `wanted` that goes with an `own` at `at`, as far as the line `end`.
    fn search(&mut self, own: u8, wanted: u8, inside: bool, at: usize, forward: bool, end: usize) -> Option<usize> {
        let (mut line, mut depth) = (self.buffer.line_of(at), 0usize);
        let end = end.min(self.buffer.line_count() - 1);
        if self.syntax.is_none() {
            let to = if forward { self.buffer.line_end(end) } else { self.buffer.line_start(end) };
            return self.plain(own, wanted, at, forward, to);
        }
        let mut range = { let own = at - self.buffer.line_start(line); if forward { own + 1..usize::MAX } else { 0..own } };
        loop {
            let (start, text) = (self.buffer.line_start(line), self.whole(line));
            // The kinds only of a line that has one of them.
            if text.iter().any(|&b| b == own || b == wanted) {
                let kinds = self.kinds(line);
                let mut found = |at: usize| {
                    if (text[at] != own && text[at] != wanted) || quoted(kinds[at]) != inside { return false; }
                    if text[at] == own { depth += 1; return false; }
                    if depth == 0 { return true; }
                    depth -= 1;
                    false
                };
                let (from, to) = (range.start.min(text.len()), range.end.min(text.len()));
                if let Some(at) = if forward { (from..to).find(|&at| found(at)) } else { (from..to).rev().find(|&at| found(at)) } { return Some(start + at); }
            }
            range = 0..usize::MAX;
            if line == end { return None; }
            if forward { line += 1; } else { line = line.checked_sub(1)?; }
        }
    }

    // The same in a text of no known language, as far as the byte `end`: a line of it may be very long.
    fn plain(&self, own: u8, wanted: u8, at: usize, forward: bool, end: usize) -> Option<usize> {
        let (mut at, mut depth, mut block) = (if forward { at + 1 } else { at }, 0usize, [0; 1 << 10]);
        let mut found = |b: u8| {
            if b == own { depth += 1; return false; }
            if b != wanted { return false; }
            if depth == 0 { return true; }
            depth -= 1;
            false
        };
        while if forward { at < end } else { at > end } {
            let from = if forward { at } else { at.saturating_sub(block.len()).max(end) };
            let wide = if forward { block.len().min(end - at) } else { at - from };
            let got = self.buffer.read(from, &mut block[..wide]);
            let part = &block[..got];
            if let Some(inside) = if forward { part.iter().position(|&b| found(b)) } else { part.iter().rposition(|&b| found(b)) } { return Some(from + inside); }
            at = if forward { from + wide } else { from };
        }
        None
    }

    /// A closing bracket typed where only blanks stand before it in its line gets the indentation of the line its pair is in.
    /// Whether that was done.
    pub fn close_bracket(&mut self, c: u8) -> Result<bool, Refused> {
        self.writable()?;
        let Some((wanted, false)) = other(c) else { return Ok(false) };
        if self.several() || self.selection().is_some() || !self.syntax.is_some_and(|language| language.opens().contains(&wanted)) { return Ok(false); }
        let line = self.line();
        let start = self.buffer.line_start(line);
        let head = self.buffer.bytes(start, self.cursor);
        if indentation(&head) < head.len() || self.begins_quoted(line) { return Ok(false); }
        let Some(pair) = self.search(c, wanted, false, self.cursor, false, line.saturating_sub(ABOVE)) else { return Ok(false) };
        let own = self.whole(self.buffer.line_of(pair));
        let mut new = own[..indentation(&own)].to_vec();
        if new == head { return Ok(false); }
        new.push(c);
        self.buffer.replace(start, self.cursor, &new)?;
        self.stand(start + new.len(), None);
        Ok(true)
    }

    /// Whether a line begun in place of `at..end` is one step deeper than this one, as after an opening bracket, and whether
    /// the bracket that closes it comes next.
    pub fn opened(&mut self, at: usize, end: usize) -> (bool, bool) {
        let Some(opens) = self.syntax.map(|language| language.opens()).filter(|opens| !opens.is_empty()) else { return (false, false) };
        let line = self.buffer.line_of(at);
        let head = self.buffer.bytes(self.buffer.line_start(line), at);
        let Some(last) = head.iter().rposition(|&b| !blank(b)).filter(|&last| opens.contains(&head[last])) else { return (false, false) };
        if quoted(self.kinds(line)[last]) { return (false, false); }
        (true, other(head[last]).is_some_and(|(close, _)| self.buffer.byte(end) == Some(close)))
    }
}

// Where the blanks at the start of `start..end` end, and where those at its end begin.
pub(crate) fn blanks(text: &Buffer, start: usize, end: usize) -> usize {
    let (mut at, mut block) = (start, [0; 64]);
    while at < end {
        let wide = block.len().min(end - at);
        let got = text.read(at, &mut block[..wide]);
        let count = indentation(&block[..got]);
        at += count;
        if count < got || got == 0 { break; }
    }
    at
}
fn kept(text: &Buffer, start: usize, end: usize) -> usize {
    let (mut at, mut block) = (end, [0; 64]);
    while at > start {
        let from = at.saturating_sub(block.len()).max(start);
        let part = &mut block[..at - from];
        text.read(from, part);
        if let Some(last) = part.iter().rposition(|&b| !blank(b)) { return from + last + 1; }
        at = from;
    }
    start
}

// `old` in capital or in small letters; what is no letter stays as it is, byte for byte.
fn cased(old: &[u8], capital: bool) -> Vec<u8> {
    let (mut new, mut at) = (Vec::with_capacity(old.len()), 0);
    while at < old.len() {
        let (c, n) = decode(old, at);
        let mut put = |c: char| { let mut bytes = [0; 4]; new.extend_from_slice(c.encode_utf8(&mut bytes).as_bytes()); };
        if n == 1 && !c.is_ascii() { new.push(old[at]); } else if capital { c.to_uppercase().for_each(&mut put); } else { c.to_lowercase().for_each(&mut put); }
        at += n;
    }
    new
}

// Where each of the `count` lines of `text` begins and ends, and where the next one begins.
fn cut(text: &[u8], count: usize) -> Result<Vec<(usize, usize, usize)>, Refused> {
    let mut lines = Vec::new();
    lines.try_reserve_exact(count).map_err(|_| Refused::NoMemory)?;
    let mut start = 0;
    while lines.len() < count {
        let next = text[start..].iter().position(|&b| b == b'\n').map(|at| start + at + 1);
        let end = next.map_or(text.len(), |next| if next - start > 1 && text[next - 2] == b'\r' { next - 2 } else { next - 1 });
        lines.push((start, end, next.unwrap_or(text.len())));
        start = next.unwrap_or(text.len());
    }
    Ok(lines)
}
// The numbers of `count` lines.
fn numbers(count: usize) -> Result<Vec<u32>, Refused> {
    let mut numbers = Vec::new();
    numbers.try_reserve_exact(count).map_err(|_| Refused::NoMemory)?;
    numbers.extend(0..count as u32);
    Ok(numbers)
}
