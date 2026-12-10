//! The screens in words, without system calls (tests/shell_host.rs, 213-APP-0158, 177-APP-0094): `screen [second
//! [keep|stretch]]`, how the compositor shows the first screen on the second (display.wit 1.4's fit); `screen place`,
//! where a screen stands on the desk (1.7's place); and data/displays.txt, which keeps both for the shell to set again at
//! its start, as the compositor forgets them when it restarts.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The file, the one 177's layout of the screens is planned in.
pub const FILE: &str = "data/displays.txt";

/// `display.wit` 1.4's `fit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit { Keep, Stretch }

impl Fit {
    pub fn name(self) -> &'static str { match self { Fit::Keep => "keep", Fit::Stretch => "stretch" } }
    pub fn from_name(word: &str) -> Option<Fit> { match word { "keep" => Some(Fit::Keep), "stretch" => Some(Fit::Stretch), _ => None } }
}

/// `display.wit` 1.7's `side`: where a screen stands against another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { RightOf, LeftOf, Below, Above }

impl Side {
    pub fn name(self) -> &'static str { match self { Side::RightOf => "right-of", Side::LeftOf => "left-of", Side::Below => "below", Side::Above => "above" } }
    pub fn from_name(word: &str) -> Option<Side> {
        match word { "right-of" => Some(Side::RightOf), "left-of" => Some(Side::LeftOf), "below" => Some(Side::Below), "above" => Some(Side::Above), _ => None }
    }
}

/// `display.wit` 1.7's `align`: the shared edge's top or left (`start`), or its bottom or right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align { Start, End }

impl Align {
    pub fn name(self) -> &'static str { match self { Align::Start => "start", Align::End => "end" } }
    pub fn from_name(word: &str) -> Option<Align> { match word { "start" => Some(Align::Start), "end" => Some(Align::End), _ => None } }
}

/// A screen's place: `name` on `side` of `other`, the edge they share at `align`. Names keep the case they were typed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place { pub name: String, pub side: Side, pub other: String, pub align: Align }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked { Desk, Show, Fit(Fit), Place(Place) }

pub const USAGE: &str = "SCREEN: SCREEN SHOWS THE DESK'S SCREENS; SCREEN SECOND SHOWS THE SECOND SCREEN; SCREEN SECOND KEEP|STRETCH: THE FIRST SHOWN ON IT IN ITS OWN SHAPE OR FILLING IT; SCREEN PLACE NAME RIGHT-OF|LEFT-OF|BELOW|ABOVE OTHER [START|END]: WHERE A SCREEN STANDS ON THE DESK; BOTH KEPT IN data/displays.txt";
pub const NAME_RULE: &str = "SCREEN: A SCREEN'S NAME IS 1 TO 16 LETTERS, DIGITS AND - (SCREEN SHOWS THEM: boot, HDMI-A-1)";

/// A name `display.wit` 1.7 takes: 1 to 16 letters, digits and `-`.
pub fn good_name(name: &str) -> bool { (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') }

/// `screen`, `screen second`, `screen second keep|stretch`, `screen place NAME SIDE OTHER [start|end]`.
pub fn parse(args: &str) -> Result<Asked, &'static str> {
    let words: Vec<&str> = args.split_whitespace().collect();
    let lower: Vec<String> = words.iter().map(|w| w.to_ascii_lowercase()).collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    match lower.as_slice() {
        [] => Ok(Asked::Desk),
        ["second"] => Ok(Asked::Show),
        ["second", fit] => Fit::from_name(fit).map(Asked::Fit).ok_or(USAGE),
        ["place", _, side, _] | ["place", _, side, _, _] => {
            let side = Side::from_name(side).ok_or(USAGE)?;
            let align = match lower.get(4) { None => Align::Start, Some(word) => Align::from_name(word).ok_or(USAGE)? };
            let (name, other) = (words[1], words[3]);
            if !good_name(name) || !good_name(other) { return Err(NAME_RULE); }
            Ok(Asked::Place(Place { name: String::from(name), side, other: String::from(other), align }))
        }
        _ => Err(USAGE),
    }
}

/// The file's text for `fit`.
pub fn text(fit: Fit) -> String {
    format!("# The screens (177): how the first is shown on the second, keep (its own shape) or stretch (filling it); screen second sets it\nsecond {}\n", fit.name())
}

/// The most of the file the shell reads, and so rewrites.
pub const MAX: usize = 8192;

/// The file's text with the fit set to `fit`: the `second keep|stretch` lines `read` takes made one, or one added; every
/// other line kept as it was, the layout's and other tracks' (177, 213-DRV-0099). An empty file becomes `text`.
pub fn updated(old: &str, fit: Fit) -> String {
    if old.trim().is_empty() { return text(fit); }
    let mut out = String::new();
    let mut set = false;
    for line in old.lines() {
        let words: alloc::vec::Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        if matches!(words.as_slice(), ["second", word] if Fit::from_name(word).is_some()) {
            if !set { out.push_str(&format!("second {}\n", fit.name())); set = true; }
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !set { out.push_str(&format!("second {}\n", fit.name())); }
    out
}

/// The line data/displays.txt keeps for `place`.
pub fn place_line(place: &Place) -> String {
    format!("place {} {} {} {}", place.name, place.side.name(), place.other, place.align.name())
}

/// A `place` line read back; None for any other line.
fn place_of(line: &str) -> Option<Place> {
    let words: Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
    let (name, side, other, align) = match words.as_slice() {
        ["place", name, side, other] => (*name, *side, *other, "start"),
        ["place", name, side, other, align] => (*name, *side, *other, *align),
        _ => return None,
    };
    if !good_name(name) || !good_name(other) { return None; }
    Some(Place { name: String::from(name), side: Side::from_name(side)?, other: String::from(other), align: Align::from_name(align)? })
}

/// The file's text with `place` set: the first line placing the same screen made this one, later ones dropped, or the
/// line added; every other line kept as it was (the fit's, the modes', other tracks'). An empty file gets a heading.
pub fn with_place(old: &str, place: &Place) -> String {
    let mut out = if old.trim().is_empty() {
        String::from("# The screens (177): where each stands on the desk; screen place sets it\n")
    } else { String::new() };
    let mut set = false;
    for line in old.lines() {
        if place_of(line).is_some_and(|p| p.name == place.name) {
            if !set { out.push_str(&place_line(place)); out.push('\n'); set = true; }
            continue;
        }
        if !old.trim().is_empty() { out.push_str(line); out.push('\n'); }
    }
    if !set { out.push_str(&place_line(place)); out.push('\n'); }
    out
}

/// The places the file keeps, in its order, for the shell to give the compositor again at its start.
pub fn places(text: &str) -> Vec<Place> { text.lines().filter_map(place_of).collect() }

/// A screen as `display.wit` 1.7's `screens` gives it: its name, size, top-left corner on the desk, and whether first.
pub struct Shown<'a> { pub name: &'a str, pub width: u16, pub height: u16, pub x: u16, pub y: u16, pub first: bool }

/// The desk in words: its size and generation, then each screen.
pub fn desk(screens: &[Shown], width: u16, height: u16, generation: u32) -> Vec<String> {
    let mut lines = alloc::vec![format!("SCREEN: THE DESK {}X{}, GENERATION {}: {} SCREEN{}", width, height, generation, screens.len(), if screens.len() == 1 { "" } else { "S" })];
    for s in screens {
        lines.push(format!("SCREEN: {} {}X{} AT {},{}{}", s.name, s.width, s.height, s.x, s.y, if s.first { ", THE FIRST" } else { "" }));
    }
    lines
}

/// The line after a place: what was set, and whether the file keeps it.
pub fn placed(place: &Place, kept: Result<(), &str>) -> String {
    let what = format!("SCREEN: {} {} {}, {}", place.name, place.side.name().to_ascii_uppercase(), place.other, place.align.name().to_ascii_uppercase());
    match kept {
        Ok(()) => format!("{what}: KEPT IN {FILE}"),
        Err(why) => format!("{what}: NOT KEPT: {FILE}: {why}"),
    }
}

/// Why the compositor refused a place, from its `desk-error`'s name.
pub fn refused(error: &str) -> String {
    let why = match error {
        "NoMemory" => "IT KEEPS THE PLACES OF 8 SCREENS AT MOST",
        "Denied" => "ONLY A CLIENT WITH NO BADGE, THE SHELL'S, MAY PLACE A SCREEN",
        "BadName" => "A SCREEN PLACED AGAINST ITSELF, OR A NAME NOT OF 1 TO 16 LETTERS, DIGITS AND -",
        other => return format!("SCREEN: THE COMPOSITOR REFUSED THE PLACE: {}", other.to_ascii_uppercase()),
    };
    format!("SCREEN: THE COMPOSITOR REFUSED THE PLACE: {why}")
}

/// The fit the file keeps; None when it names none. A line it does not know is left for the layout to come (177).
pub fn read(text: &str) -> Option<Fit> {
    text.lines().filter_map(|line| {
        let words: alloc::vec::Vec<&str> = line.split('#').next().unwrap_or("").split_whitespace().collect();
        match words.as_slice() { ["second", fit] => Fit::from_name(fit), _ => None }
    }).last()
}

/// The second screen as `mirror` gives it, or None while no monitor is offered.
pub fn second(mirror: Option<(u16, u16, Fit, u16, u16)>) -> String {
    match mirror {
        None => String::from("SCREEN: NO SECOND SCREEN: NO DISPLAY DRIVER OFFERS ONE"),
        Some((w, h, Fit::Keep, pw, ph)) => format!("SCREEN: THE SECOND SCREEN {w}X{h}, KEEP: THE FIRST SHOWN IN ITS OWN SHAPE AT {pw}X{ph}, CENTRED"),
        Some((w, h, Fit::Stretch, _, _)) => format!("SCREEN: THE SECOND SCREEN {w}X{h}, STRETCH: THE FIRST FILLS IT"),
    }
}

/// The line after a choice: what is now, and whether the file keeps it.
pub fn chosen(fit: Fit, kept: Result<(), &str>) -> String {
    let how = match fit { Fit::Keep => "IN ITS OWN SHAPE", Fit::Stretch => "FILLING IT" };
    match kept {
        Ok(()) => format!("SCREEN: THE SECOND SCREEN SHOWS THE FIRST {how} (SECOND {}), KEPT IN {FILE}", fit.name().to_ascii_uppercase()),
        Err(why) => format!("SCREEN: THE SECOND SCREEN SHOWS THE FIRST {how} (SECOND {}), NOT KEPT: {FILE}: {why}", fit.name().to_ascii_uppercase()),
    }
}
