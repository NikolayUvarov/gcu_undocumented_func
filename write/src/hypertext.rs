//! A document written as HTML (258-APP-0338): one page with its style in it, whose tags are only those of the document.
use crate::attributes::{self, Attributes};
use crate::changes::clean;
use crate::containers::Numbers;
use crate::contents::{self, Contents};
use crate::boxes::Boxed;
use crate::doc::*;
use crate::site::{Across, Down, Site, Wrap, WIDEST};
use crate::headings::Gap;
use crate::layers::{steps, Layer, Step};
use crate::paper::{millimetres as tenths, numbers, Paper};
use crate::pose::Pose;
use crate::signs::Signs;
use crate::{refers, stops};
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use crate::figure::{Figure, Painted, POINT};
use crate::pictures::within;
use crate::styles::{self as looks, allowed, between, millimetres, points, Font, Line, Manner, Says, Styles, BODY, HEADING, QUOTE, TITLE};
use crate::usual;
use crate::walls::{self, Drawn, Ground, High, Stand, Stroke, Told, Walls, USUAL};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::numbers::Form;

/// What writes the files, as they say it.
pub const GENERATOR: &str = "MIND Core write";

/// `&`, `<`, `>` and `"` as a page has them.
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() { match c { '&' => out.push_str("&amp;"), '<' => out.push_str("&lt;"), '>' => out.push_str("&gt;"), '"' => out.push_str("&quot;"), _ => out.push(c) } }
    out
}

/// An address with what it may not have written by its bytes.
pub fn plain(to: &str) -> String {
    let bytes = to.as_bytes();
    let mut out = String::with_capacity(to.len());
    for (at, &byte) in bytes.iter().enumerate() {
        let said = byte == b'%' && bytes.get(at + 1..at + 3).is_some_and(|two| two.iter().all(u8::is_ascii_hexdigit));
        if said || byte.is_ascii_alphanumeric() || b";/?:@&=+$,-_.!~*'()#".contains(&byte) { out.push(byte as char); } else { out.push_str(&format!("%{byte:02X}")); }
    }
    out
}
/// Where a link leads, as a page has it.
pub fn address(to: &str) -> String { escaped(&plain(to)) }

/// Whether a link may be followed from a page: one that runs a program is written without its address.
pub fn harmless(to: &str) -> bool {
    let scheme: String = to.chars().filter(|c| !c.is_whitespace() && !c.is_control()).take_while(|&c| c != ':').collect::<String>().to_ascii_lowercase();
    !matches!(scheme.as_str(), "javascript" | "vbscript" | "data")
}

fn tag(mark: Marks) -> &'static str { match mark { STRONG => "strong", EMPHASIS => "em", STRUCK => "del", UNDERLINE => "u", RAISED => "sup", _ => "sub" } }
pub fn title(title: &str) -> String { if title.is_empty() { String::new() } else { format!(" title=\"{}\"", escaped(title)) } }

/// Writes a document; `tags`: with the tags of HTML it was read with.
pub struct Html<'a> { document: &'a Document, tags: bool, /** Where a picture beside the document is. */ leads: Option<Leads<'a>>, /** And how many dots it has. */ sizes: Option<Sizes<'a>>, /** What is shown of things kept. */ paints: Option<Paints<'a>>, out: String, /** The footnotes in the order they are first named. */ notes: Vec<Id>, /** The boxes that were written. */ boxed: Vec<Id>, /** The numbers of the headings. */ numbers: Numbers, /** The headings that something leads to, and the names of their places. */ heads: BTreeMap<usize, String>, /** The paragraphs that have names, if there are references. */ places: BTreeMap<&'a str, usize>, /** What a list of contents is made of. */ contents: Contents, /** What the page has not. */ left: Left }

impl<'a> Html<'a> {
    pub fn new(document: &'a Document, tags: bool) -> Self { Self { document, tags, leads: None, sizes: None, paints: None, out: String::new(), notes: Vec::new(), boxed: Vec::new(), numbers: Numbers::new(document), heads: BTreeMap::new(), places: BTreeMap::new(), contents: Contents::default(), left: Left::new() } }

    fn words(&mut self, rich: &Rich) {
        let document = self.document;
        // Code goes on where nothing but what is said of it changes.
        let mut code = false;
        for step in steps(rich) {
            let goes_on = core::mem::take(&mut code);
            match step {
                Step::Open(Layer::Mark(CAPITALS)) => self.out.push_str("<span style=\"text-transform:uppercase\">"),
                Step::Open(Layer::Mark(SMALL)) => self.out.push_str("<span style=\"font-variant:small-caps\">"),
                Step::Close(Layer::Mark(CAPITALS | SMALL)) => self.out.push_str("</span>"),
                Step::Open(Layer::Mark(mark)) => self.out.push_str(&format!("<{}>", tag(mark))),
                Step::Close(Layer::Mark(mark)) => self.out.push_str(&format!("</{}>", tag(mark))),
                Step::Open(Layer::Colour([r, g, b])) => self.out.push_str(&format!("<span style=\"color:#{r:02x}{g:02x}{b:02x}\">")),
                Step::Open(Layer::Behind([r, g, b])) => self.out.push_str(&format!("<span style=\"background:#{r:02x}{g:02x}{b:02x}\">")),
                Step::Open(Layer::Font(font)) => self.out.push_str(&format!("<span style=\"font-family:{}\">", if font == Font::Sans { "Arimo,Arial,sans-serif" } else { "'PT Serif',serif" })),
                Step::Open(Layer::Size(size)) => self.out.push_str(&format!("<span style=\"font-size:{}pt\">", points(size))),
                Step::Open(Layer::Apart(apart)) => self.out.push_str(&format!("<span style=\"letter-spacing:{}pt\">", between(apart))),
                Step::Close(Layer::Colour(_) | Layer::Behind(_) | Layer::Font(_) | Layer::Size(_) | Layer::Apart(_)) => self.out.push_str("</span>"),
                Step::Open(Layer::Link(id)) => if let Some(Thing::Link { to, title: words }) = document.get(id) {
                    let to = if harmless(to) { address(to) } else { String::new() };
                    self.out.push_str(&format!("<a href=\"{to}\"{}>", title(words)));
                },
                Step::Open(Layer::Change(_)) | Step::Close(Layer::Change(_)) => {}
                Step::Close(Layer::Link(_)) => self.out.push_str("</a>"),
                Step::Words(range, look) => {
                    let text = &rich.text[range];
                    if look.object != 0 { for _ in text.chars() { self.object(look.object); } continue; }
                    let mut text = escaped(text).replace(HARD, "<br />\n");
                    // Browsers take a tab for a space, but where they are told to keep it.
                    if self.leads.is_some() && text.contains('\t') { text = text.replace('\t', TAB); }
                    if look.marks & CODE == 0 { self.out.push_str(&text); continue; }
                    if goes_on { self.out.truncate(self.out.len() - "</code>".len()); } else { self.out.push_str("<code>"); }
                    self.out.push_str(&format!("{text}</code>"));
                    code = true;
                }
            }
        }
    }

    fn object(&mut self, id: Id) {
        match self.document.get(id) {
            Some(Thing::Image { from, words, title: more, width, site, pose }) => {
                let size = if *pose == Pose::default() { None } else { self.sizes.and_then(|sizes| sizes(from)) };
                let mut style = if *width > 0 { format!("width:{width}%") } else { String::new() };
                // With the room beside it that it has on the pages here.
                if let Some(site) = site { style.push_str(&stood(site)); }
                // How high it is for its width, and how it is cut and turned within a box of its own, if its file is there.
                let mut around = None;
                if let Some(size) = size {
                    if pose.plain() {
                        let (w, h) = pose.shown(size);
                        style = format!("{}aspect-ratio:{}/{};{style}", if *width > 0 { String::new() } else { format!("width:{}px;", fine(w)) }, fine(w), fine(h));
                    } else { around = Some(format!("<span style=\"{}{}\">", caged(pose, size, *width), site.map_or(String::new(), |site| stood(&site)))); style = laid(pose, size); }
                } else if pose.cut != [0; 4] || pose.turn > 0 { leave(&mut self.left, "how pictures that are not there are cut and turned"); } else if pose.mirrored { style.push_str(";transform:scaleX(-1)"); }
                // What a page cannot say of that is told beside it.
                let beside = site.filter(|site| !matches!(*site, Site::LEFT | Site::RIGHT) || *pose != Pose::default());
                let told = if beside.is_some() || *pose != Pose::default() { format!(" {STANDS}=\"{}\"", attributes::pictured(if *pose == Pose::default() { 0 } else { *width }, beside.as_ref(), pose)) } else { String::new() };
                // One that is in the document's file goes into the page.
                let (from, own) = match within(&self.document.source, from) {
                    None => (address(&self.leads.map_or_else(|| from.clone(), |leads| leads(from))), None),
                    Some(Ok(data)) if self.out.len() + data.0.len() <= LIMIT => data,
                    Some(other) => { leave(&mut self.left, other.err().unwrap_or("pictures that would make it too large, whose words stay")); return self.out.push_str(&escaped(words)); }
                };
                if let Some(own) = own.filter(|_| !style.contains("width:")) { style = format!("width:{own}px;{style}"); }
                let style = if style.is_empty() { style } else { format!(" style=\"{}\"", style.trim_matches(';')) };
                self.out.push_str(&format!("{}<img src=\"{from}\" alt=\"{}\"{}{style}{told} />{}", around.as_deref().unwrap_or(""), escaped(words), title(more), if around.is_some() { "</span>" } else { "" }));
            }
            Some(Thing::Note(_)) => {
                let nth = self.notes.iter().position(|&note| note == id).unwrap_or_else(|| { self.notes.push(id); self.notes.len() - 1 }) + 1;
                self.out.push_str(&format!("<sup><a href=\"#note-{nth}\">{nth}</a></sup>"));
            }
            Some(Thing::Box(one)) => self.out.push_str(&format!("<span {BOX}=\"{}\"></span>", escaped(&one.name))),
            Some(Thing::Nth { of, is }) => self.out.push_str(&format!("<span {NUMBER}=\"{}\">{}</span>", escaped(of), crate::series::shown(*is))),
            Some(Thing::Refer { to, by, is }) => match self.leads.and(self.places.get(to.as_str())).and_then(|nth| self.heads.get(nth)) {
                Some(place) => { let to = format!("<a href=\"{}\" {REFER}=\"{to} {}\">{}</a>", address(&format!("#{place}")), refers::WAYS[*by as usize].3, escaped(is)); self.out.push_str(&to); }
                None => self.out.push_str(&escaped(refers::shown(*by, is))),
            },
            Some(Thing::Tag(tag)) if self.tags => self.out.push_str(tag),
            Some(Thing::Kept(kept)) => {
                let (painted, lacks) = self.paints.map_or((None, None), |paints| (paints.of)(id, kept));
                if let Some(lacks) = lacks { leave(&mut self.left, lacks); }
                if let (Some(painted), Some(figure)) = (painted, &kept.drawn) { self.figure(kept, figure, &painted); } else if kept.stands == Stands::Words { self.out.push_str(&escaped(&kept.words)); }
            }
            _ => {}
        }
    }

    // What is drawn of a thing kept, as a picture of the same place; its words are told to who does not see it.
    fn figure(&mut self, kept: &Kept, figure: &Figure, painted: &Painted) {
        let data = format!("data:image/png;base64,{}", mind::mime::base64_encode(&painted.png));
        if self.out.len() + data.len() > LIMIT { leave(&mut self.left, "pictures that would make it too large, whose words stay"); return self.out.push_str(&escaped(&kept.words)); }
        let [wide, high] = [figure.wide, figure.high].map(|side| (side as f32 / POINT as f32 * 4.0 / 3.0).max(1.0));
        let [top, right, bottom, left] = painted.over;
        // All of it, in parts of that place.
        let (across, down) = (1.0 + left + right, 1.0 + top + bottom);
        // What its style says of it in a place of its own is not how wide it is in the text.
        let part = (wide * across / 0.96 / self.document.paper.text() + 0.5).clamp(1.0, WIDEST.into()) as u8;
        let told = if figure.site.is_some() || painted.over != [0.0; 4] { format!(" {STANDS}=\"{}\"", attributes::pictured(part, figure.site.as_ref(), &Pose::default())) } else { String::new() };
        let place = match &figure.site { Some(site) if site.wrap.takes() => stood(site), Some(site) => lies(site, painted.down), None if figure.lower != 0 => format!(";vertical-align:{}px", fine(figure.lower as f32 / POINT as f32 * -4.0 / 3.0)), None => String::new() };
        let room = format!("width:{}px;aspect-ratio:{}/{}", fine(wide), fine(wide), fine(high));
        let image = |style: &str| format!("<img src=\"{data}\" alt=\"{}\" style=\"{style}\"{told} />", escaped(&kept.words));
        let image = if painted.over == [0.0; 4] { image(&format!("{room}{place}")) } else {
            format!("<span style=\"display:inline-block;{room}{}\">{}</span>", if place.contains(";position:") { place } else { format!("{place};max-width:100%;position:relative") }, image(&format!("position:absolute;max-width:none;width:{}%;height:{}%;left:{}%;top:{}%", fine(100.0 * across), fine(100.0 * down), fine(-100.0 * left), fine(-100.0 * top))))
        };
        self.out.push_str(&image);
    }

    /// Closes what `next` does not go on with, and opens what it has more.
    fn frames(&mut self, open: &[Frame], next: &[Frame]) {
        let kept = shared(open, next);
        for (depth, frame) in open.iter().enumerate().skip(kept).rev() {
            let akin = depth == kept && next.get(depth).is_some_and(|other| other.akin(frame));
            match frame {
                Frame::Quote(_) => self.out.push_str("</blockquote>\n"),
                Frame::Item(item) => { self.out.push_str("</li>\n"); if !akin { self.out.push_str(if item.from.is_some() { "</ol>\n" } else { "</ul>\n" }); } }
                Frame::Cell(cell) => {
                    self.out.push_str(if cell.head { "</th>\n" } else { "</td>\n" });
                    let next = match next.get(depth) { Some(Frame::Cell(next)) if akin => Some(next), _ => None };
                    if next.is_none_or(|next| next.row != cell.row) { self.out.push_str("</tr>\n"); }
                    if next.is_none_or(|next| next.head != cell.head) { self.out.push_str(if cell.head { "</thead>\n" } else { "</tbody>\n" }); }
                    if next.is_none() { self.out.push_str("</table>\n"); }
                }
                Frame::Note(_) => self.out.push_str("</li>\n"),
                Frame::Box(_) => self.out.push_str("</aside>\n"),
                Frame::End(_) => {}
            }
        }
        for (depth, frame) in next.iter().enumerate().skip(kept) {
            let before = if depth == kept { open.get(depth).filter(|other| other.akin(frame)) } else { None };
            match frame {
                Frame::Quote(_) => self.out.push_str("<blockquote>\n"),
                Frame::Item(item) => {
                    let signs = self.document.signs(item.signs);
                    let plain = signs.and_then(kind);
                    let sign = |said: &str| format!(" style=\"list-style-type:'{} '\"", escaped(&said.replace('\\', "\\\\").replace('\'', "\\'")));
                    if before.is_none() {
                        let mut more = plain.map_or(String::new(), |kind| format!(" type=\"{kind}\""));
                        if let Some(from) = item.from.filter(|&from| from != 1) { more += &format!(" start=\"{from}\""); }
                        if let Some(signs) = signs {
                            more += &format!(" {STANDS}=\"{}\"", escaped(&signs.words()));
                            // The room before the words is two ems and a half, if nothing is said.
                            if let Some([_, wide]) = self.numbers.wide(item.list).filter(|wide| item.from.is_some() && wide[1] > 200) { more += &format!(" style=\"padding-left:{}em\"", fine((wide + 60) as f32 / 100.0)); }
                            if item.from.is_none() { more += &sign(signs.text.text()); }
                        }
                        self.out.push_str(&format!("<{}{more}>\n", if item.from.is_some() { "ol" } else { "ul" }));
                    }
                    let own = self.numbers.said(item).filter(|_| signs.is_some() && plain.is_none() && item.from.is_some() && item.ticked.is_none()).map_or(String::new(), |said| sign(said.as_ref()));
                    self.out.push_str(&format!("<li{own}>"));
                    if let Some(ticked) = item.ticked { self.out.push_str(if ticked { "<input type=\"checkbox\" checked disabled /> " } else { "<input type=\"checkbox\" disabled /> " }); }
                }
                Frame::Cell(cell) => {
                    let before = match before { Some(Frame::Cell(before)) => Some(before), _ => None };
                    if before.is_none() { match self.document.spread(cell.spread) { Some(spread) => self.out.push_str(&spreads(spread)), None => self.out.push_str("<table>\n") } }
                    if before.is_none_or(|before| before.head != cell.head) { self.out.push_str(if cell.head { "<thead>\n" } else { "<tbody>\n" }); }
                    // Rows that only cells of those above stand in.
                    for _ in before.map_or(0, |before| before.row + 1)..cell.row { self.out.push_str("<tr></tr>\n"); }
                    if before.is_none_or(|before| before.row != cell.row) { self.out.push_str("<tr>\n"); }
                    let walls = self.document.walls(cell.walls);
                    let style: Vec<String> = side(cell.align).map(|side| format!("text-align:{side}")).into_iter().chain(walled(&walls)).collect();
                    let align = if style.is_empty() { String::new() } else { format!(" style=\"{}\"", style.join(";")) } + &if cell.walls == 0 { String::new() } else { format!(" {STANDS}=\"{}\"", attributes::written(&Attributes { walls: Told::between(&Walls::default(), &walls), ..Attributes::default() })) };
                    let across = if cell.across > 1 { format!(" colspan=\"{}\"", cell.across) } else { String::new() };
                    let down = if cell.down > 1 { format!(" rowspan=\"{}\"", cell.down) } else { String::new() };
                    self.out.push_str(&format!("<{}{align}{across}{down}>", if cell.head { "th" } else { "td" }));
                }
                Frame::Note(id) => { let nth = self.notes.iter().position(|note| note == id).unwrap_or(0) + 1; self.out.push_str(&format!("<li id=\"note-{nth}\">")); }
                Frame::Box(id) => if let Some(Thing::Box(one)) = self.document.get(*id) { let said = beside(one); self.out.push_str(&said); },
                Frame::End(_) => {}
            }
        }
    }

    // `none`: there is no room of its own above it, or below it.
    fn paragraph(&mut self, nth: usize, paragraph: &Paragraph, alone: bool, none: [bool; 2]) {
        // The boxes it calls stand before it, as what floats does.
        let document = self.document;
        for id in crate::boxes::called(document, core::slice::from_ref(paragraph)) {
            if !crate::boxes::allowed(&paragraph.within) || self.boxed.contains(&id) { continue; }
            self.boxed.push(id);
            let own: Vec<Paragraph> = document.paragraphs.iter().filter(|p| crate::boxes::of(p) == Some(id)).cloned().collect();
            self.row(document.paragraphs.len(), &own);
        }
        let mut style = String::new();
        if let Some(side) = side(paragraph.align) { style = format!("text-align:{side}"); }
        if paragraph.page.on() { if !style.is_empty() { style.push(';'); } style.push_str("break-before:page"); }
        let sheet = paragraph.page.sheet().map(|paper| format!(" {ON}=\"{}\"", paper.said()));
        let own = allowed(paragraph, paragraph.own);
        let shown = Says { above: if none[0] { Some(0) } else { own.above }, below: if none[1] { Some(0) } else { own.below }, ..own };
        if shown != Says::default() {
            for said in stands(&shown, &self.document.styles.manner(paragraph)) { if !style.is_empty() { style.push(';'); } style.push_str(&said); }
        }
        let walls = self.document.boxed(paragraph.walls);
        if paragraph.walls != 0 { for said in surrounded(&walls) { if !style.is_empty() { style.push(';'); } style.push_str(&said); } }
        // What the words leave no room for is measured from it, and alone it makes no line.
        let figures = || paragraph.rich.runs.iter().filter_map(|run| self.paints.and(self.document.figure(run.look.object)));
        if figures().any(|figure| figure.site.is_some_and(|site| !site.wrap.takes())) { if !style.is_empty() { style.push(';'); } style.push_str("position:relative"); }
        let bare = figures().filter(|figure| figure.site.is_some()).count() > 0 && figures().filter(|figure| figure.site.is_some()).count() == paragraph.text().chars().count();
        if !style.is_empty() { style = format!(" style=\"{style}\""); }
        let stops = Attributes { walls: Told::between(&walls::PLAIN, &walls), name: if self.leads.is_some() { paragraph.name.text() } else { String::new() }, contents: contents::levels(paragraph).unwrap_or(0), own, stops: paragraph.stops.clone().filter(|_| stops::takes(paragraph)), ..Attributes::default() };
        let words = attributes::written(&stops);
        if !words.is_empty() { style.push_str(&format!(" {STANDS}=\"{words}\"")); }
        style.extend(sheet);
        let name = match paragraph.kind {
            Kind::Matter | Kind::Kept => return,
            Kind::Html => { if self.tags { self.out.push_str(paragraph.text()); self.out.push('\n'); } return; }
            Kind::Rule => { self.out.push_str("<hr />\n"); return; }
            Kind::Code => {
                let language = paragraph.info.split_ascii_whitespace().next().map_or(String::new(), |name| format!(" class=\"language-{}\"", escaped(name)));
                let end = if paragraph.text().is_empty() || paragraph.text() == "\n" { "" } else { "\n" };
                self.out.push_str(&format!("<pre><code{language}>{}{end}</code></pre>\n", escaped(paragraph.text())));
                return;
            }
            Kind::Body if alone && style.is_empty() => "",
            Kind::Body => "p",
            Kind::Title => "p class=\"title\"",
            Kind::Contents(_) => "p class=\"contents\"",
            Kind::Caption => "p class=\"caption\"",
            Kind::Heading(level) => ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(level.clamp(1, 6)) - 1],
        };
        if name.is_empty() { self.words(&paragraph.rich); self.out.push('\n'); return; }
        if let Some(place) = self.heads.get(&nth) { style.insert_str(0, &format!(" id=\"{}\"", escaped(place))); }
        self.out.push_str(&format!("<{name}{style}>"));
        if paragraph.text().is_empty() && !matches!(paragraph.kind, Kind::Heading(_)) { self.out.push_str("&nbsp;"); }
        if let Some(number) = self.numbers.head(nth) { self.out.push_str(&format!("<span {HEAD}=\"\">{}{}</span>", escaped(number), if crate::headings::gap(self.document, paragraph) == Gap::Tab { "\u{2003}" } else { crate::headings::gap(self.document, paragraph).sign() })); }
        self.words(&paragraph.rich);
        if bare { self.out.push_str("<br />"); }
        self.out.push_str(&format!("</{}>\n", if name.starts_with('p') { "p" } else { name }));
        if let Some(levels) = contents::levels(paragraph).filter(|_| self.contents.any()) { self.listed(levels); }
    }
    // The lines of a list of contents: links to the headings.
    fn listed(&mut self, levels: u8) {
        self.out.push_str("<nav class=\"contents\">\n");
        for head in self.contents.heads.iter().filter(|head| head.level <= levels) {
            let aside = i32::from(head.level - 1) * contents::STEP;
            let style = if aside > 0 { format!(" style=\"margin-left:{}mm\"", millimetres(aside as i16)) } else { String::new() };
            let place = self.heads.get(&head.paragraph).map_or("", String::as_str);
            self.out.push_str(&format!("<p{style}><a href=\"{}\">{}</a></p>\n", address(&format!("#{place}")), escaped(&head.line())));
        }
        self.out.push_str("</nav>\n");
    }

    // `from`: the number of the first one in the document.
    fn row(&mut self, from: usize, paragraphs: &[Paragraph]) {
        let mut open: &[Frame] = &[];
        for (nth, paragraph) in paragraphs.iter().enumerate() {
            self.frames(open, &paragraph.within);
            open = &paragraph.within;
            if self.document.alone(paragraph).is_some() { continue; }
            let with = |other: Option<&Paragraph>| other.is_some_and(|other| shared(&other.within, open) == open.len());
            let only = !with(nth.checked_sub(1).and_then(|nth| paragraphs.get(nth))) && !with(paragraphs.get(nth + 1));
            if only && paragraph.kind == Kind::Body && paragraph.text().is_empty() && !open.is_empty() { continue; }
            // Two of one item would run together, and an empty one would not be seen.
            let beside = |other: Option<&Paragraph>| other.is_some_and(|other| other.kind == Kind::Body && other.within.len() == open.len() && shared(&other.within, open) == open.len());
            let alone = match open.last() { Some(Frame::Item(item)) => !item.loose && !paragraph.text().is_empty() && !beside(nth.checked_sub(1).and_then(|nth| paragraphs.get(nth))) && !beside(paragraphs.get(nth + 1)), Some(Frame::Cell(_)) => only, _ => false };
            // A browser knows nothing of two of one kind.
            let none = [nth.checked_sub(1), Some(nth + 1)].map(|other| other.and_then(|other| paragraphs.get(other)).is_some_and(|other| usual::close(&self.document.styles, paragraph) && usual::alike(paragraph, other)));
            self.paragraph(from + nth, paragraph, alone, none);
        }
        self.frames(open, &[]);
    }

    /// What stands between the page's `<body>` tags.
    pub fn body(self) -> String { self.whole().text }
    fn whole(mut self) -> Page {
        let document = self.document;
        if document.paragraphs.len() == 1 && document.paragraphs[0].text().is_empty() && document.paragraphs[0].kind == Kind::Body && document.paragraphs[0].within.is_empty() { return Page { text: self.out, left: self.left }; }
        let (mut from, count) = (0, document.paragraphs.len());
        let note = |paragraph: &Paragraph| paragraph.within.first().and_then(Frame::called);
        while from < count {
            let to = from + document.paragraphs[from..].iter().take_while(|p| note(p).is_none()).count();
            self.row(from, &document.paragraphs[from..to]);
            from = to + document.paragraphs[to..].iter().take_while(|p| note(p).is_some()).count();
        }
        // A note may name others: they are added as they are met.
        let mut nth = 0;
        while let Some(&id) = self.notes.get(nth) {
            if nth == 0 { self.out.push_str("<hr />\n<ol class=\"notes\">\n"); }
            let paragraphs: Vec<Paragraph> = document.paragraphs.iter().filter(|p| note(p) == Some(id)).cloned().collect();
            // Nothing leads to a heading in a note.
            self.row(count, &paragraphs);
            nth += 1;
        }
        if nth > 0 { self.out.push_str("</ol>\n"); }
        Page { text: self.out, left: self.left }
    }
}

/// Gives the address of a picture as it leads from the page.
pub type Leads<'a> = &'a dyn Fn(&str) -> String;
/// Tells how many dots a picture has.
pub type Sizes<'a> = &'a dyn Fn(&str) -> Option<(u32, u32)>;
/// What a page shows of things kept; `above`: how far those of the first page reach into the margin above its text.
#[derive(Clone, Copy)]
pub struct Paints<'a> { /** What is shown of one, and what of it the page has not. */ pub of: &'a dyn Fn(Id, &Kept) -> (Option<Painted>, Option<&'static str>), pub above: i32 }
/// Nothing is.
pub const BARE: Paints<'static> = Paints { of: &|_, _| (None, None), above: 0 };
/// The longest page that is made with pictures in it.
pub const LIMIT: usize = 64 << 20;

/// A web page, and what it has not of the document.
pub struct Page { pub text: String, pub left: Left }

fn side(align: Align) -> Option<&'static str> { match align { Align::Own => None, Align::Left => Some("left"), Align::Centre => Some("center"), Align::Right => Some("right"), Align::Both => Some("justify") } }

/// A tab for a browser.
const TAB: &str = "<span style=\"white-space:pre\">&#9;</span>";
const STYLE: &str = "body{max-width:46em;margin:2em auto;padding:0 1em;font-family:serif;line-height:1.5}h1,h2,h3,h4,h5,h6{line-height:1.2}.title{font-size:2.2em;text-align:center}.caption{font-size:.9em;font-style:italic}pre,code{font-family:monospace}pre{overflow-x:auto;background:#f4f4f4;padding:.6em}blockquote{border-left:3px solid #bbb;margin-left:0;padding-left:1em}table{border-collapse:collapse}td,th{border:1px solid #999;padding:.2em .5em;vertical-align:top}img{max-width:100%}.notes{font-size:.9em}";

/// Where a page says how it looks, and the paper it is for if that is not the usual one.
const SHEET: &str = "<style>";
const PAPER: &str = "@page{size:";
/// The paper that a page written here is for.
pub fn paper(page: &str) -> Option<Paper> {
    let said = page.split(SHEET).nth(1)?.strip_prefix(PAPER)?.split('}').next()?;
    let (size, margins) = said.split_once(";margin:")?;
    let [wide, high] = numbers(size)?[..] else { return None };
    Paper { wide, high, margins: numbers(margins)?.try_into().ok()?, ..Paper::default() }.sound()
}

/// What the line of a page's head that says how a kind of paragraphs looks begins with; the same words are in a file of Markdown.
const LOOKS: &str = "<meta name=\"write-";
/// How the kinds of paragraphs look in a page written here.
pub fn styles(page: &str) -> Styles {
    let mut styles = Styles::default();
    for line in page.split("<body>").next().unwrap_or("").split(LOOKS).skip(1) {
        let Some((name, words)) = line.split('>').next().and_then(|line| line.strip_suffix("\" /")).and_then(|line| line.split_once("\" content=\"")) else { continue };
        let was = styles;
        if styles.takes(name, &plainly(words)).is_none() { styles = was; }
    }
    styles
}
/// What a paragraph of a page written here says of itself, in the words that a file of Markdown has for it.
pub const STANDS: &str = "data-write";
/// The paper from there on, in the same words: for a browser all pages are as the first.
pub const ON: &str = "data-paper";
/// The series that a number in a caption is of.
pub const NUMBER: &str = "data-number";
/// The box that a sign calls by its name, and the name of one.
pub const BOX: &str = "data-box";
/// What a reference leads to, by its name, and what it says of it.
pub const REFER: &str = "data-reference";
/// What stands around the number of a heading, which is made anew.
pub const HEAD: &str = "data-heading";
/// What `escaped` was made of.
fn plainly(text: &str) -> String { let mut out = String::with_capacity(text.len()); mind::xml::unescape(text, &mut out); out }
/// Those words read; none if one of them is not known.
pub fn standing(words: &str) -> Option<Attributes> {
    let mut all = Attributes::default();
    for word in words.split_ascii_whitespace() {
        if let Some(name) = word.strip_prefix('#') { all.name = Some(name).filter(|name| refers::sound(name))?.into(); }
        else if let Some(stops) = word.strip_prefix("tabs=") { all.stops = stops::read(stops)?; }
        else if word == ".contents" { all.contents = contents::USUAL; }
        else if let Some(levels) = word.strip_prefix("levels=").filter(|_| all.contents > 0) { all.contents = levels.parse().ok().filter(|levels| (1..=6).contains(levels))?; }
        else if all.own.takes(word).is_none() { let (name, value) = word.split_once('=')?; all.walls.takes(name, value)?; }
    }
    all.own.sound().then_some(all)
}
// The same for a browser; `manner`: how the paragraph looks with it.
fn stands(own: &Says, manner: &Manner) -> Vec<String> {
    let page = own.page.map(|_| String::from("break-before:auto"));
    let (pt, mm) = (|name: &str, n: Option<u16>| n.map(|n| format!("{name}:{}pt", points(n))), |name: &str, n: Option<i16>| n.map(|n| format!("{name}:{}mm", millimetres(n))));
    let not = |name: &str, on: Option<bool>| on.map(|_| format!("{name}:{}", if name.starts_with("text") { "none" } else { "normal" }));
    [page, pt("margin-top", own.above), pt("margin-bottom", own.below), mm("margin-left", own.left), mm("margin-right", own.right), mm("text-indent", own.first), own.line.map(|_| format!("line-height:{}", high(manner))), pt("font-size", own.size), not("font-weight", own.bold), not("font-style", own.italic), not("text-decoration", own.underlined), not("text-transform", own.capitals), not("font-variant", own.small)].into_iter().flatten().collect()
}

// The lines around a paragraph and what is behind it.
fn surrounded(walls: &Walls) -> Vec<String> {
    let mut all = Vec::new();
    for ((line, room), side) in walls.lines.iter().zip(walls.room).zip(["top", "right", "bottom", "left"]) {
        if line.thick > 0 { all.extend([format!("border-{side}:{}", drawn(line)), format!("padding-{side}:{}mm", tenths(room))]); }
    }
    if let Ground::Ink(ink) = walls.ground { all.extend(behind(ink)); }
    all
}
fn drawn(line: &Stroke) -> String {
    let ([r, g, b], double) = (line.ink, line.drawn == Drawn::Double);
    format!("{}pt {} #{r:02x}{g:02x}{b:02x}", walls::points(line.thick.saturating_mul(if double { 3 } else { 1 })), ["solid", "dotted", "dashed", "double"][line.drawn as usize])
}
fn behind(ink: [u8; 3]) -> impl Iterator<Item = String> {
    let [r, g, b] = ink;
    [format!("background:#{r:02x}{g:02x}{b:02x}")].into_iter().chain(walls::dark(ink).then(|| "color:#fff".into()))
}
// How a cell looks, where that is not what the page's own style says of all.
fn walled(walls: &Walls) -> Vec<String> {
    let mm = |n: u16| format!("{}mm", tenths(n));
    let mut all = Vec::new();
    for (line, side) in walls.lines.iter().zip(["top", "right", "bottom", "left"]) {
        if line.thick == 0 { all.push(format!("border-{side}:none")); }
        else if *line != USUAL { all.push(format!("border-{side}:{}", drawn(line))); }
    }
    match walls.ground {
        Ground::Own => {}
        Ground::Bare => all.push("background:none".into()),
        Ground::Ink(ink) => all.extend(behind(ink)),
    }
    match walls.stand { Stand::Top => {} Stand::Middle => all.push("vertical-align:middle".into()), Stand::Bottom => all.push("vertical-align:bottom".into()) }
    if let High::Least(high) | High::Exact(high) = walls.high { all.push(format!("height:{}", mm(high))); }
    if walls.room != walls::ROOM { all.push(format!("padding:{}", walls.room.map(mm).join(" "))); }
    all
}

// A table begins that is spread out so.
fn spreads(spread: &Spread) -> String {
    let mm = |tenths: i64| format!("{}{}.{}mm", if tenths < 0 { "-" } else { "" }, tenths.abs() / 10, tenths.abs() % 10);
    let mut style = String::new();
    let wide = |tenths: u32| if spread.part { format!("{}.{}%", tenths / 10, tenths % 10) } else { mm(i64::from(tenths)) };
    if !spread.columns.is_empty() { style += &format!("table-layout:fixed;width:{};", wide(spread.whole())); }
    if matches!(spread.align, Align::Centre | Align::Right) { style += "margin-left:auto;"; }
    if spread.align == Align::Centre { style += "margin-right:auto;"; }
    if spread.indent != 0 { style += &format!("margin-left:{};", mm(i64::from(spread.indent))); }
    let mut out = format!("<table {STANDS}=\"{}\" style=\"{}\">\n", attributes::written(&Attributes::of_table(spread)), style.trim_end_matches(';'));
    if !spread.columns.is_empty() { out += "<colgroup>"; for &own in &spread.columns { out += &format!("<col style=\"width:{}\" />", wide(own.into())); } out += "</colgroup>\n"; }
    out
}
// The letters of a font for a browser.
fn face(font: Font) -> &'static str { match font { Font::Serif => "\"PT Serif\",serif", Font::Sans => "Arimo,Arial,sans-serif", Font::Mono => "monospace" } }
// How high a line is there.
fn high(manner: &Manner) -> String {
    let (need, whole) = if manner.font == Font::Sans { (1242, 108) } else { (1375, 120) };
    let part = |hundredths: u16| need * u32::from(hundredths) / whole;
    let line = |line: u32| format!("{}.{:03}", line / 1000, line % 1000);
    match manner.line {
        Line::Part(hundredths) => line(part(hundredths)),
        Line::Least(high) if u32::from(high) * 1000 <= u32::from(manner.size) * part(100) => line(part(100)),
        Line::Least(high) | Line::Exact(high) => points(high) + "pt",
    }
}
// The same for a browser: what a kind has of its own is said of its tag, and nothing goes aside in lists, tables and notes.
// `body`: what goes on in all tags, if it is not the body's own.
fn letters(manner: &Manner, body: Option<&Manner>) -> String {
    let (face, line) = (face(manner.font), high(manner));
    let colour = manner.colour.map_or(String::new(), |[r, g, b]| format!(";color:#{r:02x}{g:02x}{b:02x}"));
    let mark = |on: bool, all: bool, yes: &'static str, no: &'static str| if on { yes } else if all && body.is_some() { no } else { "" };
    let all = body.unwrap_or(manner);
    let marks = mark(manner.capitals, all.capitals, ";text-transform:uppercase", ";text-transform:none").to_string() + mark(manner.small, all.small, ";font-variant:small-caps", ";font-variant:normal") + if body.is_some() { mark(manner.underlined, all.underlined, UNDERLINED, ";text-decoration:none") } else { "" };
    let apart = if manner.apart != 0 { format!(";letter-spacing:{}pt", between(manner.apart)) } else if all.apart != 0 { ";letter-spacing:normal".into() } else { String::new() };
    format!("font-family:{face};font-size:{}pt{apart};font-weight:{};font-style:{};line-height:{line}{colour}{marks};text-align:{}", points(manner.size), if manner.bold { "bold" } else { "normal" }, if manner.italic { "italic" } else { "normal" }, side(manner.align).unwrap_or("left"))
}
// A line under the words of a tag is drawn in all that is in it, so the page itself has none.
const UNDERLINED: &str = ";text-decoration:underline";
fn block(manner: &Manner) -> String {
    let mut out = format!("margin:{}pt {}mm {}pt {}mm;text-indent:{}mm", points(manner.above), millimetres(manner.right), points(manner.below), millimetres(manner.left), millimetres(manner.first.max(-manner.left)));
    if manner.page { out.push_str(";break-before:page"); }
    out
}
fn sheet(styles: &Styles) -> String {
    let body = styles.of(BODY);
    let mut out = format!("body{{max-width:46em;margin:2em auto;padding:0 1em;{}}}p{{{}{}}}", letters(&body, None), block(&body), if body.underlined { UNDERLINED } else { "" });
    for (sort, tag) in [(HEADING, "h1"), (HEADING + 1, "h2"), (HEADING + 2, "h3"), (HEADING + 3, "h4"), (HEADING + 4, "h5"), (HEADING + 5, "h6"), (QUOTE, "blockquote p"), (looks::CODE, "pre"), (TITLE, ".title"), (looks::CAPTION, ".caption")] {
        let manner = styles.of(sort);
        out.push_str(&format!("{tag}{{{};{}}}", letters(&manner, Some(&body)), block(&manner)));
    }
    out + "li p,td p,th p{margin-left:0;margin-right:0;text-indent:0}code{font-family:monospace}pre code{font:inherit}pre{overflow-x:auto;background:#f4f4f4;padding:5pt;text-indent:0}blockquote{border-left:3px solid #bbb;margin-left:0;padding-left:1em}table{border-collapse:collapse}td,th{border:1px solid #999;padding:.2em .5em;vertical-align:top}img{max-width:100%}.notes{font-size:.82em}"
}

// The headings that a link or a list of contents leads to, and what their places are called: their words, as such links say them.
fn heads(document: &Document, contents: &Contents) -> BTreeMap<usize, String> {
    let wanted: BTreeSet<String> = document.things.iter().filter_map(|thing| if let Thing::Link { to, .. } = thing { to.strip_prefix('#').map(str::to_lowercase) } else { None }).collect();
    let (mut all, mut met) = (BTreeMap::new(), BTreeSet::new());
    let led = refers::wanted(document);
    if wanted.is_empty() && led.is_empty() && !contents.any() { return all; }
    for (nth, paragraph) in document.paragraphs.iter().enumerate().filter(|(_, p)| matches!(p.kind, Kind::Title | Kind::Heading(_))) {
        let name = slug(&crate::clip::words(document, paragraph));
        // Links lead to the first one of such words; the others have a number behind them.
        let first = !met.contains(&name);
        if !(first && wanted.contains(&name) || contents.of(nth).is_some()) { met.insert(name); continue; }
        let own = if first && !name.is_empty() { name.clone() } else { (1..).map(|count| format!("{name}-{count}")).find(|other| !met.contains(other) && !wanted.contains(other)).unwrap_or_default() };
        met.extend([name, own.clone()]);
        all.insert(nth, own);
    }
    // What references lead to and has no place yet.
    for (name, nth) in refers::places(document).into_iter().filter(|(name, _)| led.contains(name)) {
        if all.contains_key(&nth) { continue; }
        let own = core::iter::once(String::from(name)).chain((1..).map(|count| format!("{name}-{count}"))).find(|other| !met.contains(other) && !wanted.contains(other)).unwrap_or_default();
        met.insert(own.clone());
        all.insert(nth, own);
    }
    all
}

/// The document as a page of its own, its changes accepted. Tags of HTML it was read with stay out: they could bring a program or another's page.
pub fn page(document: &Document, name: &str, leads: Leads, sizes: Sizes, paints: Paints) -> Page {
    let (mut document, led, mut lacks) = (clean(document), document.source.format != Format::Markdown, Left::new());
    if let Some(other) = crate::ends::without(&document, &mut lacks) { document = Cow::Owned(other); }
    if led {
        let mut paragraphs = document.paragraphs.clone();
        let styles = usual::led(&document.styles, &mut paragraphs);
        if styles != document.styles { document = Cow::Owned(Document { paragraphs, styles, paper: document.paper, things: document.things.clone(), comments: document.comments.clone(), originals: document.originals.clone(), ..Document::default() }); }
    }
    if document.paragraphs.iter().any(|p| p.page.sheet().is_some()) {
        // Nothing says there how far heads and feet are from the edges.
        let mut other = document.into_owned();
        for paragraph in &mut other.paragraphs { if let Some(paper) = paragraph.page.sheet().copied() { paragraph.page = Paper { ends: crate::paper::ENDS, ..paper }.into(); } }
        other.paper.ends = crate::paper::ENDS;
        crate::sheets::settled(&mut other, |a, b| a == b);
        if crate::sheets::papers(&other).len() > 1 { leave(&mut lacks, "sheets of other sizes: a browser prints all pages on the first"); }
        document = Cow::Owned(other);
    }
    let document = &*document;
    let heading = document.paragraphs.iter().find(|p| p.kind == Kind::Title).or_else(|| document.paragraphs.iter().find(|p| matches!(p.kind, Kind::Heading(_))));
    let title = heading.map_or(name, |p| p.text()).replace(OBJECT, "").replace([SOFT, HARD], " ");
    let contents = Contents::new(document);
    // The title of a list of contents looks as a heading, and its lines stand close.
    let listed = if contents.any() { let manner = document.styles.of(HEADING); format!("p.contents{{{};{}}}nav p{{margin-top:0;margin-bottom:3pt;text-indent:0}}", letters(&manner, Some(&document.styles.of(BODY))), block(&manner)) } else { String::new() };
    let Page { mut text, mut left } = Html { leads: Some(leads), sizes: Some(sizes), paints: Some(paints), heads: heads(document, &contents), places: if refers::any(document) { refers::places(document) } else { BTreeMap::new() }, contents, ..Html::new(document, false) }.whole();
    left.append(&mut lacks);
    let above = if paints.above > 0 { format!("body{{padding-top:{}px}}", fine(paints.above as f32 / POINT as f32 * 4.0 / 3.0)) } else { String::new() };
    text.insert_str(0, &format!("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\" />\n<meta name=\"generator\" content=\"{GENERATOR}\" />\n<title>{}</title>\n{}{SHEET}{}{}{}{above}</style>\n</head>\n<body>\n", escaped(title.trim()), document.styles.said().iter().map(|(name, words)| format!("{LOOKS}{name}\" content=\"{}\" />\n", escaped(words))).collect::<String>(), if document.paper == Paper::default() { String::new() } else { format!("{PAPER}{};margin:{}}}", document.paper.size("mm ") + "mm", document.paper.sides("mm ") + "mm") }, if document.styles == Styles::default() { String::from(STYLE) } else { sheet(&document.styles) }, if text.contains(TAB) { format!("body{{tab-size:{}mm}}", tenths(document.styles.step)) } else { String::new() } + &listed));
    text.push_str("</body>\n</html>\n");
    Page { text, left }
}

// A list's signs by the one letter there is for them.
fn kind(signs: &Signs) -> Option<char> {
    if signs.text.text() != "%n." { return None; }
    match signs.form { Form::Letter => Some('A'), Form::LowerLetter => Some('a'), Form::Roman => Some('I'), Form::LowerRoman => Some('i'), _ => None }
}

// Where something lies in its paragraph that the words leave no room for, however wide it is; `down`: how far below its line that is, if
// its place is measured from the sheet's edge.
fn lies(site: &Site, down: Option<i32>) -> String {
    let across = match site.across { Across::Right => String::from("right:0"), Across::Middle => String::from("left:50%;transform:translateX(-50%)"), Across::At(n) => format!("left:{}mm", millimetres(n)), Across::Left => String::from("left:0") };
    let down = match site.down { Down::Lower(n) => format!("{}mm", millimetres(n)), Down::Sheet(_) => format!("{}px", fine(down.unwrap_or(0) as f32 / POINT as f32 * 4.0 / 3.0)) };
    format!(";max-width:none;position:absolute;{across};top:{down}{}", if site.wrap == Wrap::Behind { ";z-index:-1" } else { "" })
}

// What a box begins with.
fn beside(one: &Boxed) -> String {
    let mut style = format!("box-sizing:border-box;width:{}mm", millimetres(one.wide as i16));
    for said in walled(&one.walls) { style.push_str(&format!(";{said}")); }
    style.push_str(&stood(&one.site));
    format!("<aside {BOX}=\"{}\" {STANDS}=\"{}\" style=\"{style}\">\n", escaped(&one.name), attributes::boxing(one))
}

// A number with two places behind its point at most.
fn fine(n: f32) -> String { let text = format!("{n:.2}"); String::from(text.trim_end_matches('0').trim_end_matches('.')) }
// The room of a picture that is cut and turned: as wide as all of it then is.
fn caged(pose: &Pose, size: (u32, u32), width: u8) -> String {
    let own = pose.shown(size);
    let (wide, high) = pose.around(own);
    let across = if width > 0 { format!("{}%", fine(f32::from(width) * wide / own.0)) } else { format!("{}px;max-width:100%", fine(wide)) };
    format!("display:inline-block;position:relative;width:{across};aspect-ratio:{}/{}", fine(wide), fine(high))
}
// All of the picture in that room: the middle of what is seen of it is in the middle there, and it is turned around that.
fn laid(pose: &Pose, size: (u32, u32)) -> String {
    let (own, left) = (pose.shown(size), pose.left());
    let (room, whole) = (pose.around(own), (own.0 / left.0, own.1 / left.1));
    let cut = pose.cut.map(|side| f32::from(side) / 10.0);
    let middle = (cut[3] + left.0 * 50.0, cut[0] + left.1 * 50.0);
    let mut out = format!("position:absolute;max-width:none;width:{}%;height:{}%;left:{}%;top:{}%;transform-origin:{}% {}%", fine(100.0 * whole.0 / room.0), fine(100.0 * whole.1 / room.1), fine(50.0 - middle.0 * whole.0 / room.0), fine(50.0 - middle.1 * whole.1 / room.1), fine(middle.0), fine(middle.1));
    if pose.turn > 0 || pose.mirrored { out.push_str(&format!(";transform:{}{}", if pose.turn > 0 { format!("rotate({}deg)", tenths(pose.turn)) } else { String::new() }, if pose.mirrored { " scaleX(-1)" } else { "" })); }
    if cut.iter().any(|side| *side > 0.0) { out.push_str(&format!(";clip-path:inset({})", cut.map(|side| format!("{}%", fine(side.max(0.0)))).join(" "))); }
    out
}

// Where a picture stands, as a page can say it: at the side it is nearer to with the words beside it, or by itself between them. How far down
// it is, is not said: a page has no sheets.
fn stood(site: &Site) -> String {
    let left = match site.across { Across::Right => return String::from(if site.wrap == Wrap::Apart { ";display:block;margin:0 0 4pt auto" } else { ";float:right;margin:0 0 4pt 9pt" }), Across::At(n) => n.max(0), _ => 0 };
    let far = if left > 0 { format!("{}mm", crate::styles::millimetres(left)) } else { String::from("0") };
    match (site.wrap, site.across) {
        (_, Across::Middle) => String::from(";display:block;margin:0 auto 4pt auto"),
        (Wrap::Apart, _) => format!(";display:block;margin:0 0 4pt {far}"),
        _ => format!(";float:left;margin:0 9pt 4pt {far}"),
    }
}
