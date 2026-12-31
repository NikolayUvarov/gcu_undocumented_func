//! What is copied and put in elsewhere, links and pictures (258-APP-0339). A copy is a document of its own, so that it can be
//! put into another one; the system's clipboard gets its words.
use crate::boxes::{self, Boxed};
use crate::changes::{accepted, any};
use crate::comments::{spot, standing};
use crate::containers::{adopted, List};
use crate::doc::*;
use crate::styles::Says;
use crate::editing::{fixed, halved, unlisted, weight, Done, Editor, Place, Selected, ROOM};
use crate::tables::{filled, firsts, narrowed};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The words of a document as plain text: a paragraph a line, items with their signs, a table's cells apart by tabs.
pub fn plain(document: &Document) -> String {
    let mut out = String::new();
    let mut numbers: BTreeMap<Id, u32> = BTreeMap::new();
    let paragraphs = &document.paragraphs;
    for (nth, paragraph) in paragraphs.iter().enumerate() {
        let before = nth.checked_sub(1).map(|at| &paragraphs[at]);
        let known = before.map_or(0, |before| shared(&before.within, &paragraph.within));
        // Two cells of one row stand on one line.
        let beside = before.and_then(|before| before.within.get(known)).zip(paragraph.within.get(known)).is_some_and(|(a, b)| matches!((a, b), (Frame::Cell(a), Frame::Cell(b)) if a.table == b.table && a.row == b.row));
        if nth > 0 { out.push(if beside { '\t' } else { '\n' }); }
        for (depth, frame) in paragraph.within.iter().enumerate() {
            let Frame::Item(item) = frame else { continue };
            if depth < known { out.push_str("  "); continue; }
            let number = numbers.entry(item.list).and_modify(|n| *n += 1).or_insert(item.from.unwrap_or(1));
            match List::of(item) { List::Bullets => out.push_str("- "), List::Numbers => out += &format!("{number}. "), List::Boxes => out.push_str(if item.ticked == Some(true) { "[x] " } else { "[ ] " }) }
        }
        out.push_str(&words(document, paragraph));
    }
    out
}
/// A paragraph's words, a picture's and a note's among them.
pub fn words(document: &Document, paragraph: &Paragraph) -> String {
    if paragraph.raw() { return paragraph.rich.text.clone(); }
    let mut out = String::new();
    // What was taken out is not said.
    for (range, look) in paragraph.rich.spans().filter(|(_, look)| document.change(look.change).is_none_or(|change| change.gone.is_none())) {
        match document.get(look.object) {
            Some(Thing::Image { words, .. }) => out.push_str(words),
            Some(Thing::Note(name)) => out += &format!("[{name}]"),
            Some(Thing::Kept(kept)) if kept.stands == Stands::Words => out.push_str(&kept.words),
            Some(Thing::Count(count)) => out.push_str(crate::ends::sign(*count)),
            Some(Thing::Nth { is, .. }) => out.push_str(&crate::series::shown(*is)),
            Some(Thing::Refer { by, is, .. }) => out.push_str(crate::refers::shown(*by, is)),
            Some(Thing::Tag(_) | Thing::Kept(_) | Thing::Spot(_) | Thing::Box(_)) => {}
            _ => out.extend(paragraph.rich.text[range].chars().map(|c| match c { HARD => '\n', SOFT => ' ', c => c })),
        }
    }
    out
}

/// Plain text as a document: a line a paragraph, empty lines between them left out.
pub fn from_text(text: &str) -> Document {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let one = !text.contains('\n');
    Document { paragraphs: text.split('\n').filter(|line| one || !line.trim().is_empty()).map(Paragraph::body).collect(), ..Document::default() }
}

impl Editor {
    /// What is selected, as a document of its own, with the comments it has whole.
    pub fn taken(&self) -> Option<Document> {
        let (from, to) = self.selection()?;
        let mut paragraphs = self.document.paragraphs[from.paragraph..=to.paragraph].to_vec();
        // The words of a box go along with its sign, all of them, and stand behind all others.
        let called = if self.document.paragraphs[from.paragraph].within.first() == self.document.paragraphs[to.paragraph].within.first() && boxes::of(&paragraphs[0]).is_some() { Vec::new() } else {
            let mut cut = paragraphs.clone();
            let last = cut.len() - 1;
            cut[last].rich = cut[last].rich.part(0..to.at);
            cut[0].rich = cut[0].rich.part(from.at..cut[0].text().len());
            boxes::called(&self.document, &cut)
        };
        let stays = |p: &Paragraph| boxes::of(p).is_none_or(|id| !called.contains(&id));
        // A selection that ends within such a box ends before it.
        let cut = [from, to].map(|place| Some(place.at).filter(|_| stays(&self.document.paragraphs[place.paragraph])));
        paragraphs.retain(stays);
        let common = paragraphs.windows(2).map(|pair| shared(&pair[0].within, &pair[1].within)).min().unwrap_or(paragraphs[0].within.len());
        let (one, last) = (paragraphs.len() == 1, paragraphs.len() - 1);
        for (nth, paragraph) in paragraphs.iter_mut().enumerate() {
            let (start, end) = (cut[0].filter(|_| nth == 0).unwrap_or(0), cut[1].filter(|_| nth == last).unwrap_or(paragraph.text().len()));
            let part = start > 0 || end < paragraph.text().len();
            paragraph.rich = paragraph.rich.part(start..end);
            paragraph.within.drain(..common);
            (paragraph.origin, paragraph.page) = (None, if nth > 0 { core::mem::take(&mut paragraph.page) } else { Opens::default() });
            // Words out of a heading or a block are words.
            if one && (part || !(fixed(paragraph) || paragraph.kind == Kind::Code)) { *paragraph = Paragraph { rich: core::mem::take(&mut paragraph.rich), ..Paragraph::default() }; }
            if part && fixed(paragraph) { *paragraph = Paragraph { rich: Rich::plain(&paragraph.rich.text), within: core::mem::take(&mut paragraph.within), ..Paragraph::default() }; }
        }
        let whole = standing(&self.document).into_iter().filter(|(_, extent)| from <= extent.from && extent.to <= to).filter_map(|(id, _)| Some((id, self.document.comments.get(&id)?.clone()))).collect();
        paragraphs.extend(self.document.paragraphs.iter().filter(|p| boxes::of(p).is_some_and(|id| called.contains(&id))).map(|p| Paragraph { origin: None, ..p.clone() }));
        // What was taken out stays where it is, and what was put in is words like others.
        let firsts = firsts(&paragraphs);
        let mut taken = Document { paragraphs: filled(paragraphs, 0), comments: whole, things: self.document.things.clone(), last: self.document.last, containers: self.document.containers.clone(), originals: self.document.originals.clone(), ..Document::default() };
        narrowed(&mut taken, &firsts);
        Some(accepted(taken))
    }

    /// A copy put in at the cursor, in the place of what is selected.
    pub fn paste(&mut self, clip: &Document) -> Done {
        if any(clip) { return self.paste(&accepted(clip.clone())); }
        if weight(&self.document.paragraphs) + weight(&clip.paragraphs) > ROOM { return Err("There is no room for so much text"); }
        if clip.paragraphs.is_empty() { return Err("There is nothing to put in"); }
        if !self.document.has_room(clip) { return Err("There is no room for so many pictures"); }
        self.step(|editor| { editor.erase_selected()?; let by = editor.imported(clip); editor.beside_sheets(|editor| editor.pasted(by)) })
    }

    // Its containers and things with numbers of this document.
    pub(crate) fn imported(&mut self, clip: &Document) -> Vec<Paragraph> {
        let (mut ids, mut things): (BTreeMap<Id, Id>, BTreeMap<Id, Id>) = (BTreeMap::new(), BTreeMap::new());
        let mut paragraphs = clip.paragraphs.clone();
        let boxed: BTreeSet<Id> = boxes::called(clip, &paragraphs).into_iter().filter(|_| boxes::allowed(&self.here().within) && self.here().kind != Kind::Code).collect();
        let names = crate::refers::parted_names(&self.document, clip, &mut paragraphs);
        for paragraph in &mut paragraphs {
            paragraph.origin = None;
            // What a file says of itself stands at its beginning only.
            if paragraph.kind == Kind::Matter { *paragraph = Paragraph { kind: Kind::Code, ..Paragraph::body(paragraph.text()) }; }
            let mut rich = Rich::default();
            for (range, look) in paragraph.rich.spans() {
                let mut look = look;
                // Its comments are others now; those that it has not whole stay where they are.
                let said: Vec<Id> = clip.said(look.said).iter().filter(|id| clip.comments.contains_key(id)).map(|id| *ids.entry(*id).or_insert_with(|| self.document.number())).collect();
                look.said = self.document.say(said);
                if let Some(id) = spot(clip, look.object) {
                    if let Some(&id) = ids.get(&id).filter(|_| clip.comments.contains_key(&id)) { let object = self.document.thing(Thing::Spot(id)); rich.push(&paragraph.rich.text[range], Look { object, said: look.said, ..Look::default() }); }
                    continue;
                }
                for id in [&mut look.link, &mut look.object, &mut look.face] {
                    let Some(thing) = clip.get(*id) else { *id = 0; continue };
                    if matches!(thing, Thing::Box(_)) && !boxed.contains(id) { *id = 0; continue; }
                    let document = &mut self.document;
                    // A picture that comes along has another address here.
                    let mut other = None;
                    if let Thing::Image { from, words, title, width, site, pose } = thing {
                        if let Some(taken) = clip.source.album.get(from).filter(|_| !things.contains_key(id)) { other = Some(Thing::Image { from: document.receives(from, taken), words: words.clone(), title: title.clone(), width: *width, site: *site, pose: *pose }); }
                    }
                    if let Thing::Box(one) = thing { other = Some(Thing::Box(Boxed { name: boxes::unused(document), ..one.clone() })); }
                    // So has what a reference that comes along leads to.
                    if let Thing::Refer { to, by, is } = thing { if let Some(to) = names.get(to) { other = Some(Thing::Refer { to: to.clone(), by: *by, is: is.clone() }); } }
                    let thing = other.as_ref().unwrap_or(thing);
                    *id = *things.entry(*id).or_insert_with(|| match thing {
                        // A note's mark leads to the note of its name, if there is one here.
                        Thing::Note(_) => document.things.iter().position(|other| other == thing).map(|at| at as Id + 1).filter(|&id| document.paragraphs.iter().any(|p| p.within.first() == Some(&Frame::Note(id)))).unwrap_or(0),
                        _ => document.things.iter().rposition(|other| other == thing).map_or_else(|| { let new = document.thing(thing.clone()); if let Some(said) = clip.originals.get(id) { document.originals.insert(new, said.clone()); } new }, |at| at as Id + 1),
                    });
                }
                if look.object == 0 && paragraph.rich.text[range.clone()].contains(OBJECT) { continue; }
                rich.push(&paragraph.rich.text[range], look);
            }
            paragraph.rich = rich;
            let mut style = |id: Id| clip.get(id).map_or(0, |thing| *things.entry(id).or_insert_with(|| self.document.things.iter().rposition(|other| other == thing).map_or_else(|| self.document.thing(thing.clone()), |at| at as Id + 1)));
            (paragraph.face, paragraph.walls) = (style(paragraph.face), style(paragraph.walls));
            for frame in &mut paragraph.within { if let Frame::Cell(cell) = frame { (cell.face, cell.spread, cell.walls) = (style(cell.face), style(cell.spread), style(cell.walls)); } }
            let mut number = |id: Id| *ids.entry(id).or_insert_with(|| self.document.number());
            // A note is not copied as one: its words are. A box is, with its sign.
            paragraph.within.retain_mut(|frame| match frame { Frame::Box(id) => things.get(id).filter(|_| boxed.contains(id)).map(|new| *id = *new).is_some(), frame => !matches!(frame, Frame::Note(_) | Frame::End(_)) });
            for frame in &mut paragraph.within {
                match frame { Frame::Quote(id) => *id = number(*id), Frame::Item(item) => (item.list, item.item) = (number(item.list), number(item.item)), Frame::Cell(cell) => cell.table = number(cell.table), Frame::Note(_) | Frame::Box(_) | Frame::End(_) => {} }
            }
        }
        for (old, new) in ids {
            if let Some(said) = clip.containers.get(&old) { self.document.containers.insert(new, said.clone()); }
            if let Some(comment) = clip.comments.get(&old) { let said = comment.said.iter().map(|one| Remark::new(&one.who, &one.when, &one.words)).collect(); self.document.comments.insert(new, Comment { said, done: comment.done }); }
        }
        paragraphs
    }

    fn pasted(&mut self, by: Vec<Paragraph>) -> Done {
        // The words of boxes stand behind all others.
        let (boxed, by): (Vec<Paragraph>, Vec<Paragraph>) = by.into_iter().partition(|p| boxes::of(p).is_some());
        if by.is_empty() { return Err("There is nothing to put in"); }
        let end = self.document.paragraphs.len();
        if !boxed.is_empty() { self.put(end..end, boxed); }
        self.pasted_here(by)
    }
    fn pasted_here(&mut self, mut by: Vec<Paragraph>) -> Done {
        let Place { paragraph: nth, at } = self.selected.cursor;
        let here = self.here().clone();
        let bare = |p: &Paragraph| p.within.is_empty() && p.kind == Kind::Body && p.align == Align::Own && !p.page.on() && p.own == Says::default() && p.stops.is_none() && p.walls == 0;
        if fixed(&here) { return Err("This is kept as the file has it"); }
        // What is put in the midst of a comment's words is one of them.
        let around = self.document.around(self.selected.cursor);
        for paragraph in by.iter_mut().filter(|p| !p.raw() && !fixed(p)) { self.document.said_too(&mut paragraph.rich, &around); }
        // Programs' texts and what is kept as a file has it have no changes.
        let mine = if self.document.recording && !by.iter().any(|p| p.raw() || fixed(p)) { self.mine() } else { 0 };
        if mine != 0 { for paragraph in &mut by { let end = paragraph.rich.text.len(); paragraph.rich.dress(0..end, |look| look.change = mine); paragraph.end = mine; } }
        // A change does not say that a page begins: taken back, one that was put in leaves that to what comes after it.
        self.missed |= mine != 0 && by.iter().any(|p| p.page.on());
        let lay = |editor: &mut Self, range: core::ops::Range<usize>, by: Vec<Paragraph>| if mine != 0 { editor.lay(range, by) } else { editor.put(range, by) };
        if here.kind == Kind::Code {
            let clip = Document { paragraphs: by, things: self.document.things.clone(), ..Document::default() };
            let text = plain(&clip);
            let mut other = here;
            other.rich.replace(at..at, &Rich::plain(&text));
            self.put(nth..nth + 1, alloc::vec![other]);
            self.put_cursor(nth, at + text.len());
            return Ok(());
        }
        if by.len() == 1 && bare(&by[0]) && here.kind != Kind::Rule {
            let mut other = here;
            other.rich.replace(at..at, &by[0].rich);
            lay(self, nth..nth + 1, alloc::vec![other]);
            self.put_cursor(nth, at + by[0].rich.text.len());
            return Ok(());
        }
        // Items put into a list become items of it; everything else stands where the cursor's paragraph does.
        let mut around = here.within.clone();
        if let (Some(Frame::Item(own)), Some(Frame::Item(first))) = (here.within.last().copied(), by[0].within.first().copied()) {
            if by.iter().all(|p| matches!(p.within.first(), Some(Frame::Item(_)))) {
                around.pop();
                for paragraph in &mut by { if let Some(Frame::Item(item)) = paragraph.within.first_mut() { if item.list == first.list { (item.list, item.from, item.loose, item.ticked) = (own.list, own.from, own.loose, own.ticked.map(|_| item.ticked.unwrap_or(false))); } } }
            }
        }
        let (mut head, mut tail) = (here.clone(), here.clone());
        (head.rich, head.end) = (here.rich.part(0..at), mine);
        tail.rich = here.rich.part(at..here.text().len());
        tail.page = Opens::default();
        if head.text().is_empty() { head.name.clear(); } else { tail.name.clear(); }
        halved(&self.document, &mut head, &mut tail);
        let mut all = Vec::with_capacity(by.len() + 2);
        // Words go on where the cursor is; anything else begins after it.
        let mut by = by.into_iter().map(|mut p| { let plain = bare(&p); p.within = around.iter().copied().chain(p.within).collect(); if !crate::contents::allowed(&p.within) { unlisted(&mut p); } (plain, p) }).collect::<Vec<_>>();
        if here.kind == Kind::Rule { all.push(here.clone()); }
        else if by[0].0 && !head.text().is_empty() { head.rich.append(&by.remove(0).1.rich); all.push(head); }
        else if !head.text().is_empty() { all.push(head); }
        else if here.page.on() { by[0].1.page = here.page.or(&by[0].1.page); }
        let words = by.last().is_some_and(|(plain, _)| *plain);
        all.extend(by.into_iter().map(|(_, p)| p));
        let mut to = Place { paragraph: nth + all.len() - 1, at: all.last().map_or(0, |p| p.text().len()) };
        // The end that was here is that of what stands last now, or of an empty paragraph after a table or a line across the page.
        let ends = all.last().is_some_and(|last| (mine == 0 || last.kind != Kind::Rule) && crate::changes::caged(last) == crate::changes::caged(&here));
        if here.kind != Kind::Rule && (!tail.text().is_empty() || mine != 0 && !ends) {
            if words { if let Some(last) = all.last_mut() { last.rich.append(&tail.rich); last.end = tail.end; if last.name.is_empty() { last.name = tail.name; } } } else { all.push(tail); to = Place { paragraph: nth + all.len() - 1, at: 0 }; }
        } else if here.kind != Kind::Rule && ends { if let Some(last) = all.last_mut() { last.end = here.end; } }
        let frames = all.last().map(|p| p.within.clone()).unwrap_or_default();
        let end = adopted(&self.document.paragraphs, nth, &frames, &mut all);
        let count = all.len();
        lay(self, nth..end, all);
        self.put_cursor(to.paragraph, to.at);
        self.mend(nth..nth + count);
        Ok(())
    }

    // --- Links and pictures ---

    /// The link the cursor is in or at the end of, and the words it has.
    pub fn link(&self) -> Option<(Id, Place, Place)> {
        let Place { paragraph, at } = self.selection().map_or(self.selected.cursor, |(from, _)| from);
        let rich = &self.document.paragraphs[paragraph].rich;
        let id = [rich.look(at).link, if at > 0 { rich.look(crate::editing::before(&rich.text, at)).link } else { 0 }].into_iter().find(|&id| id != 0)?;
        let mut spans = rich.spans().filter(|(range, look)| look.link == id && range.start <= at + OBJECT.len_utf8());
        // The stretch of it that is here: the same link may stand elsewhere in the paragraph too.
        let mut found = spans.next()?.0;
        for (range, look) in rich.spans() { if look.link == id && range.start == found.end { found.end = range.end; } else if look.link == id && range.start <= at && range.start > found.end { found = range; } }
        Some((id, Place { paragraph, at: found.start }, Place { paragraph, at: found.end }))
    }
    /// What is selected becomes a link, or the link here leads elsewhere; without either `to` itself is put in as one.
    pub fn set_link(&mut self, to: &str, title: &str) -> Done {
        let to = to.trim();
        let (selected, link) = (self.selection(), self.link());
        if to.is_empty() {
            let Some((_, from, end)) = link else { return if selected.is_some() { self.looks(|look| look.link = 0) } else { Err("A link needs an address") } };
            return self.on(from, end, |look| look.link = 0);
        }
        if self.here().raw() || fixed(self.here()) { return Err("A program's text has no links"); }
        let id = self.document.thing(Thing::Link { to: String::from(to), title: String::from(title.trim()) });
        if selected.is_some() { return self.looks(|look| look.link = id); }
        if let Some((_, from, end)) = link { return self.on(from, end, |look| look.link = id); }
        self.step(|editor| {
            let look = Look { link: id, ..Look::default() };
            let mut words = Rich::default();
            words.push(to, look);
            editor.pasted(alloc::vec![Paragraph { rich: words, ..Paragraph::default() }])
        })
    }
    // Looks of a stretch, with the cursor left where it is.
    fn on(&mut self, from: Place, to: Place, change: impl Fn(&mut Look)) -> Done {
        let was = self.selected;
        self.selected = Selected { cursor: to, anchor: Some(from) };
        let done = self.looks(change);
        self.selected = was;
        done
    }

    /// The picture at the cursor, or before it.
    pub fn image(&self) -> Option<(Place, Id)> {
        let cursor = self.selection().map_or(self.selected.cursor, |(from, _)| from);
        let near = [Some(cursor), Some(self.beside(cursor, true, false)).filter(|before| before.paragraph == cursor.paragraph)];
        near.into_iter().flatten().find_map(|place| { let id = self.document.paragraphs[place.paragraph].rich.look(place.at).object; matches!(self.document.get(id), Some(Thing::Image { .. })).then_some((place, id)) })
    }
    /// A picture put in, or the one here changed.
    pub fn set_image(&mut self, image: Thing) -> Done {
        let old = self.image();
        self.step(|editor| {
            let id = editor.document.thing(image);
            if let Some((place, old)) = old {
                let was = editor.selected;
                // Its frame stays what the file has.
                if let Some(said) = editor.document.originals.get(&old).cloned() { editor.document.originals.insert(id, said); }
                let mut other = editor.document.paragraphs[place.paragraph].clone();
                other.rich.dress(place.at..place.at + OBJECT.len_utf8(), |look| look.object = id);
                editor.put(place.paragraph..place.paragraph + 1, alloc::vec![other]);
                editor.selected = was;
                return Ok(());
            }
            editor.erase_selected()?;
            if editor.here().raw() || editor.here().kind == Kind::Rule || fixed(editor.here()) { return Err("A picture stands in a text"); }
            editor.object(id);
            Ok(())
        })
    }
}
