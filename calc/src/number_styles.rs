//! Formats as OpenDocument keeps them (ODF 1.3 part 3, 16.29; 259-APP-0291): not a line of signs but an element for each
//! thing shown, and a style of its own for each part, chosen by conditions. A format is written so and read back into the
//! line it was, or into another that shows the same.
use crate::format::{Colour, Condition, Format, Part, Piece, Sign, COLOURS};
use crate::xml::{local, Tag};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The text with the signs XML has a meaning for as references, and without those no XML may have.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c { '&' => out += "&amp;", '<' => out += "&lt;", '>' => out += "&gt;", '"' => out += "&quot;", '\t' | '\n' | '\r' | ' '..='\u{FFFD}' | '\u{10000}'.. => out.push(c), _ => out.push('\u{FFFD}') }
    }
    out
}

const RGB: [&str; 8] = ["#000000", "#0000ff", "#00ffff", "#00ff00", "#ff00ff", "#ff0000", "#ffffff", "#ffff00"];
fn sign(sign: Sign) -> &'static str { match sign { Sign::Less => "<", Sign::LessOrSame => "<=", Sign::More => ">", Sign::MoreOrSame => ">=", Sign::Same => "=", Sign::Other => "!=" } }

/// The style `name` for a format, with those of its parts before it.
pub fn write(format: &Format, name: &str, out: &mut String) {
    let parts = &format.parts;
    // Without conditions the parts have those of their places: above 0, below 0, 0, texts.
    let own = |sign: Sign| Some(Condition { sign, than: 0.0 });
    let conditions: Vec<Option<Condition>> = if parts.iter().any(|part| part.condition.is_some()) { parts.iter().map(|part| part.condition).collect() } else {
        match parts.len() { 1 => alloc::vec![None], 2 => alloc::vec![own(Sign::MoreOrSame), None], 3 => alloc::vec![own(Sign::More), own(Sign::Less), None], _ => alloc::vec![own(Sign::More), own(Sign::Less), own(Sign::Same), None] }
    };
    // The one without a condition takes the rest; where each has one, the rest is shown without a format.
    let rest = conditions.iter().position(Option::is_none);
    let mut maps = String::new();
    for (at, (part, condition)) in parts.iter().zip(&conditions).enumerate() {
        let Some(condition) = condition else { continue };
        element(part, &format!("{}P{}", name, at), "", out);
        maps += &format!("<style:map style:condition=\"value(){}{}\" style:apply-style-name=\"{}P{}\"/>", escape(sign(condition.sign)), condition.than, name, at);
    }
    let general = Format::plain();
    element(rest.map_or(&general.parts[0], |at| &parts[at]), name, &maps, out);
}

fn element(part: &Part, name: &str, maps: &str, out: &mut String) {
    let has = |what: fn(&Piece) -> bool| part.pieces.iter().any(what);
    let length = has(|piece| matches!(piece, Piece::Length(..)));
    let kind = if part.is_date() { if has(|piece| matches!(piece, Piece::Year(_) | Piece::Month(_) | Piece::Day(_))) { "date" } else { "time" } } else if has(|piece| *piece == Piece::Percent) { "percentage" } else if has(|piece| *piece == Piece::Whole) { "text" } else { "number" };
    *out += &format!("<number:{}-style style:name=\"{}\"{}{}>", kind, name, if maps.is_empty() && name.contains('P') { " style:volatile=\"true\"" } else { "" }, if length { " number:truncate-on-overflow=\"false\"" } else { "" });
    if let Some(colour) = part.colour { *out += &format!("<style:text-properties fo:color=\"{}\"/>", RGB[colour as usize]); }
    if part.is_date() { date(part, out); } else { number(part, out); }
    *out += maps;
    *out += &format!("</number:{}-style>", kind);
}

fn text(text: &str, out: &mut String) { *out += &format!("<number:text>{}</number:text>", escape(text)); }

fn date(part: &Part, out: &mut String) {
    let long = |long: bool| if long { " number:style=\"long\"" } else { "" };
    for (at, piece) in part.pieces.iter().enumerate() {
        match piece {
            Piece::Text(said) => text(said, out),
            Piece::Point => text(".", out),
            Piece::Percent => text("%", out),
            Piece::Digit(digit) => text(digit.encode_utf8(&mut [0; 4]), out),
            Piece::Year(letters) => *out += &format!("<number:year{}/>", long(*letters > 2)),
            Piece::Month(letters) => *out += &format!("<number:month{}{}/>", long(matches!(letters, 2 | 4)), if *letters > 2 { " number:textual=\"true\"" } else { "" }),
            Piece::Day(letters) => *out += &format!("<number:{}{}/>", if *letters > 2 { "day-of-week" } else { "day" }, long(matches!(letters, 2 | 4..))),
            Piece::Hour(letters) | Piece::Length('h', letters) => *out += &format!("<number:hours{}/>", long(*letters > 1)),
            Piece::Minute(letters) | Piece::Length('m', letters) => *out += &format!("<number:minutes{}/>", long(*letters > 1)),
            Piece::Second(letters) | Piece::Length(_, letters) => {
                let digits = match part.pieces.get(at + 1) { Some(Piece::Part(digits)) => format!(" number:decimal-places=\"{}\"", digits), _ => String::new() };
                *out += &format!("<number:seconds{}{}/>", long(*letters > 1), digits);
            }
            Piece::Half => *out += "<number:am-pm/>",
            Piece::Part(_) | Piece::General | Piece::Whole | Piece::Power(..) | Piece::Over(..) => {}
        }
    }
}

fn number(part: &Part, out: &mut String) {
    let pieces = &part.pieces;
    let is_digit = |piece: &Piece| matches!(piece, Piece::Digit(_) | Piece::Point | Piece::Power(..) | Piece::Over(..));
    let (first, last) = (pieces.iter().position(is_digit), pieces.iter().rposition(is_digit));
    let mut at = 0;
    while at < pieces.len() {
        match &pieces[at] {
            Piece::Text(said) => text(said, out),
            Piece::Percent => text("%", out),
            Piece::Whole => *out += "<number:text-content/>",
            Piece::General => *out += "<number:number number:min-integer-digits=\"1\"/>",
            Piece::Point if !pieces.iter().any(|piece| matches!(piece, Piece::Digit(_))) => text(".", out),
            _ => if let (Some(first), Some(last)) = (first, last) { digits(part, &pieces[first..=last], out); at = last; },
        }
        at += 1;
    }
}

// The digits and what stands between them, one element.
fn digits(part: &Part, pieces: &[Piece], out: &mut String) {
    if let Some(Piece::Over(above, below, given)) = pieces.iter().find(|piece| matches!(piece, Piece::Over(..))) {
        let count = |which: &[char]| pieces.iter().filter(|piece| matches!(piece, Piece::Digit(digit) if which.contains(digit))).count();
        *out += "<number:fraction";
        if count(&['0', '#', '?']) > 0 { *out += &format!(" number:min-integer-digits=\"{}\"", count(&['0', '?'])); }
        *out += &format!(" number:min-numerator-digits=\"{0}\" loext:max-numerator-digits=\"{0}\"", above);
        *out += &match given { Some(given) => format!(" number:denominator-value=\"{}\"/>", given), None => format!(" number:min-denominator-digits=\"{}\" number:max-denominator-value=\"{}\"/>", below, "9".repeat(*below)) };
        return;
    }
    let end = pieces.iter().position(|piece| matches!(piece, Piece::Power(..))).unwrap_or(pieces.len());
    let point = pieces.iter().position(|piece| *piece == Piece::Point).unwrap_or(end);
    let of = |pieces: &[Piece], which: &[char]| pieces.iter().filter(|piece| matches!(piece, Piece::Digit(digit) if which.contains(digit))).count();
    let (whole, fraction) = (&pieces[..point], &pieces[point.min(end)..end]);
    let (places, always) = (of(fraction, &['0', '#', '?']), fraction.iter().filter(|piece| matches!(piece, Piece::Digit(_))).enumerate().filter(|(_, piece)| **piece == Piece::Digit('0')).map(|(at, _)| at + 1).last().unwrap_or(0));
    let mut told = format!(" number:decimal-places=\"{}\" number:min-decimal-places=\"{}\"", places, always);
    let blank = of(whole, &['?']);
    // `?` is a digit's room: the first of the digits there are always.
    told += &format!(" number:min-integer-digits=\"{}\"", of(whole, &['0', '?']));
    if blank > 0 { told += &format!(" loext:max-blank-integer-digits=\"{}\"", blank); }
    if of(fraction, &['?']) > 0 { told += " number:decimal-replacement=\" \""; } else if always < places { told += " number:decimal-replacement=\"\""; }
    if part.groups { told += " number:grouping=\"true\""; }
    if part.thousands > 0 { told += &format!(" number:display-factor=\"1{}\"", "000".repeat(part.thousands as usize)); }
    if let Some(Piece::Power(plus, digits)) = pieces.get(end) {
        *out += &format!("<number:scientific-number{} number:min-exponent-digits=\"{}\" number:exponent-interval=\"{}\" number:forced-exponent-sign=\"{}\"/>", told, digits, of(whole, &['0', '#', '?']).max(1), plus);
        return;
    }
    // Texts among the digits: how many digits before the point are after each.
    let mut inside = String::new();
    for (at, piece) in whole.iter().enumerate() { if let Piece::Text(said) = piece { inside += &format!("<number:embedded-text number:position=\"{}\">{}</number:embedded-text>", of(&whole[at..], &['0', '#', '?']), escape(said)); } }
    *out += &format!("<number:number{}{}", told, if inside.is_empty() { "/>".into() } else { format!(">{}</number:number>", inside) });
}

/// A file's number styles as they are read.
#[derive(Default)]
pub struct Styles {
    /// Each style's own part, and which others it goes to.
    all: BTreeMap<String, One>,
    now: Option<(String, One)>,
    // The element whose text is being read.
    text: Option<Said>,
    /// The sign an empty currency symbol stands for.
    pub currency: Option<&'static str>,
}
#[derive(Clone, Default)]
struct One { code: String, date: bool, percent: bool, length: bool, colour: Option<Colour>, maps: Vec<(String, String)>, digits: Option<Digits>, /** It shows what no format can say. */ beyond: bool }
#[derive(Clone, Default)]
struct Digits { whole: usize, blank: usize, places: Option<usize>, always: usize, replaced: Option<bool>, groups: bool, thousands: usize, power: Option<(usize, usize, bool)>, inside: Vec<(usize, String)> }
enum Said { Text(String), Currency(String), Inside(usize, String) }

fn value<'a>(tag: &Tag<'a>, name: &str) -> Option<&'a str> { core::str::from_utf8(tag.attribute(name)?).ok() }

/// The country's own currency: an empty symbol is that of the document's language.
pub fn currency_of(country: &str) -> Option<&'static str> {
    Some(match country { "US" | "CA" | "AU" | "NZ" => "$", "GB" => "£", "RU" => "₽", "JP" | "CN" => "¥", "UA" => "₴", "KZ" => "₸", "PL" => "zł", "CH" => "CHF", "DE" | "FR" | "ES" | "IT" | "NL" | "BE" | "AT" | "FI" | "IE" | "PT" | "GR" | "SK" | "SI" | "EE" | "LV" | "LT" | "LU" | "MT" | "CY" | "HR" => "€", _ => return None })
}

impl Styles {
    /// Whether the tag was one of a number style's, and was taken.
    pub fn start(&mut self, tag: &Tag) -> bool {
        let name = core::str::from_utf8(local(tag.name)).unwrap_or("");
        let Some((_, one)) = &mut self.now else {
            let Some(kind) = name.strip_suffix("-style").filter(|kind| matches!(*kind, "number" | "currency" | "percentage" | "date" | "time" | "boolean" | "text") && tag.name.starts_with(b"number:")) else { return false };
            let one = One { date: matches!(kind, "date" | "time"), percent: kind == "percentage", length: value(tag, "truncate-on-overflow") == Some("false"), ..One::default() };
            let named = String::from(value(tag, "name").unwrap_or(""));
            if tag.empty { self.all.insert(named, one); } else { self.now = Some((named, one)); }
            return true;
        };
        let long = value(tag, "style") == Some("long");
        let number = |name: &str| value(tag, name).and_then(|value| value.parse::<usize>().ok());
        let repeated = |c: &str, long: bool| c.repeat(1 + long as usize);
        match name {
            "text" => if !tag.empty { self.text = Some(Said::Text(String::new())); },
            "currency-symbol" => if tag.empty { put(one, self.currency.unwrap_or("¤")); } else { self.text = Some(Said::Currency(String::new())); },
            "embedded-text" => if !tag.empty { self.text = Some(Said::Inside(number("position").unwrap_or(0), String::new())); },
            "text-content" => one.code.push('@'),
            "boolean" => one.code += "General",
            "text-properties" => one.colour = value(tag, "color").and_then(|rgb| RGB.iter().position(|other| other.eq_ignore_ascii_case(rgb))).map(|at| COLOURS[at].1),
            "map" => if let (Some(condition), Some(to)) = (value(tag, "condition"), value(tag, "apply-style-name")) { one.maps.push((condition.replace("&gt;", ">").replace("&lt;", "<").replace("value()", "").replace("!=", "<>"), to.into())); },
            "year" => one.code += if long { "yyyy" } else { "yy" },
            "month" => { let textual = value(tag, "textual") == Some("true"); one.code += &if textual { format!("mm{}", repeated("m", long)) } else { repeated("m", long) }; }
            "day" => one.code += &repeated("d", long),
            "day-of-week" => one.code += &format!("dd{}", repeated("d", long)),
            "hours" | "minutes" | "seconds" => {
                let letters = repeated(&name[..1], long);
                // The first of a length of time takes all that is above it.
                if one.length { one.code += &format!("[{}]", letters); one.length = false; } else { one.code += &letters; }
                if let Some(places) = number("decimal-places").filter(|&places| places > 0) { one.code += &format!(".{}", "0".repeat(places.min(9))); }
            }
            "am-pm" => one.code += "AM/PM",
            "number" | "scientific-number" => {
                let factor = value(tag, "display-factor").map_or(0, |factor| factor.bytes().filter(|&b| b == b'0').count() / 3);
                let digits = Digits {
                    whole: number("min-integer-digits").unwrap_or(0).min(30), blank: number("max-blank-integer-digits").unwrap_or(0).min(30), places: number("decimal-places").map(|places| places.min(30)), always: number("min-decimal-places").or(number("decimal-places")).unwrap_or(0).min(30),
                    replaced: value(tag, "decimal-replacement").map(|text| text == " "), groups: value(tag, "grouping") == Some("true"), thousands: factor.min(5), inside: Vec::new(),
                    power: (name == "scientific-number").then(|| (number("min-exponent-digits").unwrap_or(2).clamp(1, 5), number("exponent-interval").unwrap_or(1).clamp(1, 9), value(tag, "forced-exponent-sign") != Some("false"))),
                };
                if tag.empty { digits.write(&mut one.code); } else { one.digits = Some(digits); }
            }
            "fraction" => {
                if let Some(whole) = number("min-integer-digits") { one.code += &if whole == 0 { String::from("# ") } else { format!("{} ", "0".repeat(whole.min(30))) }; }
                let above = number("max-numerator-digits").or(number("min-numerator-digits")).unwrap_or(1).clamp(1, 5);
                let below = number("max-denominator-value").map_or(number("min-denominator-digits").unwrap_or(1), |most| format!("{}", most).len()).clamp(1, 5);
                one.code += &"?".repeat(above);
                one.code.push('/');
                one.code += &number("denominator-value").filter(|&given| given > 0).map_or("?".repeat(below), |given| format!("{}", given));
            }
            "era" | "quarter" | "week-of-year" => one.beyond = true,
            _ => {}
        }
        true
    }

    pub fn text(&mut self, text: &str) { if let Some(Said::Text(said) | Said::Currency(said) | Said::Inside(_, said)) = &mut self.text { *said += text; } }

    pub fn end(&mut self, name: &[u8]) {
        let Some((_, one)) = &mut self.now else { return };
        match local(name) {
            b"text" | b"currency-symbol" | b"embedded-text" => match self.text.take() {
                Some(Said::Text(said) | Said::Currency(said)) => put(one, &said),
                Some(Said::Inside(at, said)) => if let Some(digits) = &mut one.digits { digits.inside.push((at, said)); },
                None => {}
            },
            b"number" => if let Some(digits) = one.digits.take() { digits.write(&mut one.code); },
            name if name.ends_with(b"-style") => if let Some((name, one)) = self.now.take() { self.all.insert(name, one); },
            _ => {}
        }
    }

    /// The format the style is; None: there is no such style, or `calc` has no format like it.
    pub fn format(&self, name: &str) -> Option<String> {
        let one = self.all.get(name).filter(|one| !one.beyond)?;
        let code = |one: &One| { let colour = one.colour.and_then(|colour| COLOURS.iter().find(|(_, other)| *other == colour)).map_or(String::new(), |(name, _)| format!("[{}{}]", name[..1].to_uppercase(), &name[1..])); format!("{}{}", colour, one.code) };
        let mut conditions: Vec<&str> = one.maps.iter().map(|(condition, _)| condition.as_str()).collect();
        for condition in &mut conditions { *condition = condition.trim(); }
        let plain = matches!(conditions.as_slice(), [] | [">=0"] | [">0", "<0"] | [">0", "<0", "=0"]);
        let mut line = String::new();
        for (condition, to) in &one.maps {
            if !plain { line += &format!("[{}]", condition.trim()); }
            line += &code(self.all.get(to).filter(|one| !one.beyond)?);
            line.push(';');
        }
        line += &code(one);
        if line.is_empty() { return Some(String::from("General")); }
        Format::new(&line).ok().map(|_| line)
    }
}

// A text among a format's signs: as it is where it cannot be taken for one, in quotes otherwise.
fn put(one: &mut One, text: &str) {
    // The sign of percents is one, whatever stands beside it.
    if let Some((before, after)) = text.split_once('%').filter(|_| one.percent) { put(one, before); one.code.push('%'); return put(one, after); }
    if text.is_empty() { return; }
    let plain = |c: char| matches!(c, ' ' | '$' | '-' | '+' | '/' | '(' | ')' | ':' | '€' | '£' | '₽') || one.date && matches!(c, '.' | ',');
    if text.chars().all(plain) { one.code += text; } else if text.contains('"') { for c in text.chars() { one.code.push('\\'); one.code.push(c); } } else { one.code += &format!("\"{}\"", text); }
}

impl Digits {
    fn write(&self, code: &mut String) {
        // Nothing said of the places after the point: as many as the number has.
        if self.places.is_none() && self.power.is_none() && self.inside.is_empty() && !self.groups && self.thousands == 0 && self.whole <= 1 { *code += "General"; return; }
        let interval = self.power.map_or(1, |power| power.1);
        let least = self.whole.max(if self.groups { 4 } else { 1 }).max(interval).max(self.inside.iter().map(|(at, _)| at + 1).max().unwrap_or(0));
        for left in (1..=least).rev() {
            code.push(if left > self.whole { '#' } else if left > self.whole - self.blank.min(self.whole) { '?' } else { '0' });
            if self.groups && left == 4 { code.push(','); }
            for (_, text) in self.inside.iter().filter(|(at, _)| *at == left - 1) { *code += &format!("\"{}\"", text.replace('"', "")); }
        }
        let places = self.places.unwrap_or(0);
        if places > 0 { code.push('.'); for place in 0..places { code.push(if place < self.always { '0' } else if self.replaced == Some(true) { '?' } else { '#' }); } }
        for _ in 0..self.thousands { code.push(','); }
        if let Some((digits, _, plus)) = self.power { *code += &format!("E{}{}", if plus { '+' } else { '-' }, "0".repeat(digits)); }
    }
}
