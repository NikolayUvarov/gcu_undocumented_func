//! `wm`'s Settings (000-APP-0048): one window for what can be configured, opened from the top bar or with Alt+S. Its
//! first pages are the desktop background's (000-APP-0047, 000-APP-0050), kept in `data/wm.conf`: the picture, what is
//! shown over it, and its motion, under one heading (100005-APP-0214). The date and time page
//! sets the clock through the shell, at once and without a question (000-APP-0055, 000-APP-0060). The screen page sets
//! wm's scale and the pointer's size and colour (000-APP-0061), kept in `data/wm.conf` too. The network page opens what
//! shows or sets each part of the network: `wifi`, and the shell's commands in `console` (550-APP-0033). The other
//! system pages are to read and say where each setting is made. Every row and page answers Enter and a click: it changes, or a line
//! says why not (000-APP-0056). Host-tested in tests/wm_host.rs.
use crate::aquarium;
use crate::background::{Config, Face, Picture, Place, COMPLEXITY, FACES, PATTERNS, TEXT_SIZES, TIME_SIZES};
use crate::keys::{Code, Key};
use crate::tui::widgets::{Edit, InputLine};
use crate::tui::{Grid, Rect, Theme};
use alloc::{format, string::String, vec::Vec};

/// The pages: the background's three first (100005-APP-0214), the picture, what is shown over it and what moves it, then
/// the system's.
pub const PAGES: [&str; 8] = ["Picture", "Time and CPU", "Motion", "Keyboard", "Date and time", "Network", "Sound", "Screen"];
/// The heading the background's pages stand under in the pages' column beside a page (100005-APP-0214).
pub const GROUP: &str = "Background";
/// The background's pages (100005-APP-0214); Settings opens on the picture's.
pub const PICTURE: usize = 0;
pub const TIME: usize = 1;
pub const MOTION: usize = 2;
/// Whether page `page` is one of the background's (100005-APP-0214).
pub fn background_page(page: usize) -> bool { page <= MOTION }
// Whether page `page` has rows to set (a page to read says so instead).
fn enterable(page: usize) -> bool { background_page(page) || [KEYBOARD, DATE, NETWORK, SOUND, SCREEN].contains(&page) }
/// The background's rows, by number: each of its pages shows some of them (`page_rows`).
pub const ROWS: [&str; 19] = ["Picture", "Image file", "Pattern", "Speed", "Contrast", "Complexity", "Brightness", "Time", "Seconds", "Time size", "Date",
    "CPU load", "Free memory", "Battery", "Network", "Text size", "Place", "Face", "Frames"];
// The rows ← and → step through (the others: the file typed, and boxes ticked).
const STEPPED: [usize; 11] = [0, 2, 3, 4, 5, 6, 9, 15, 16, 17, FRAMES_ROW];
// The moving pattern's frames (`frame-ms`): auto, then the times between them offered, in ms.
const FRAMES_ROW: usize = 18;
const FRAMES: [Option<u32>; 10] = [None, Some(100), Some(250), Some(500), Some(1000), Some(2000), Some(5000), Some(10_000), Some(30_000), Some(60_000)];
const FILE: usize = 1;
/// The background page's rows 1 to 5 while the picture is the aquarium (000-APP-0171), its Frames row the frames a
/// second: what the pattern and the image do not need there.
pub const SCENE_ROWS: [&str; 5] = ["Motion", "Camera", "Fish", "Scene light", "Animation"];
/// The aquarium's water and sand colours (000-APP-0175), then its intelligence (000-APP-0174): their rows after the
/// others while the picture is the aquarium, the page scrolling down to them: the two colours on or off; the
/// intelligence on or off, where it runs, each fish's decisions a second and a step's time for them (µs). The light's
/// palette after the colours (000-APP-0181).
pub const COLOUR_ROWS: [&str; 3] = ["Water", "Sand", "Palette"];
const ICON_ROW: usize = ROWS.len();
pub const WATER_ROW: usize = ICON_ROW + 1;
const SAND_ROW: usize = WATER_ROW + 1;
pub const PALETTE_ROW: usize = WATER_ROW + 2;
pub const MIND_ROWS: [&str; 4] = ["Fish brain", "Runs on", "Decisions", "Budget"];
pub const MIND_ROW: usize = WATER_ROW + COLOUR_ROWS.len();
const BRAIN_ROW: usize = MIND_ROW + 1;
const RATE_ROW: usize = MIND_ROW + 2;
const BUDGET_ROW: usize = MIND_ROW + 3;
// The decisions' budgets offered, µs a step.
const BUDGETS: [u16; 8] = [250, 500, 1000, 1500, 2000, 3000, 4000, 5000];
/// The aquarium's workload (000-APP-0180), after the intelligence and apart from it: the most fish, how many of each
/// hundred of the light's beams stand, and how finely the fish are drawn.
pub const WORK_ROWS: [&str; 3] = ["Fish at most", "Beams", "Detail"];
pub const WORK_ROW: usize = MIND_ROW + MIND_ROWS.len();
const BEAMS_ROW: usize = WORK_ROW + 1;
const DETAIL_ROW: usize = WORK_ROW + 2;
/// What the phone's tilt steers from (100005-APP-0206), after the workload; where the horizon lies (100005-APP-0214).
pub const STEER_ROWS: [&str; 3] = ["Steering", "Always swim", "Horizon"];
pub const STEER_ROW: usize = WORK_ROW + WORK_ROWS.len();
pub const SWIM_ROW: usize = STEER_ROW + 1;
pub const HORIZON_ROW: usize = SWIM_ROW + 1;
/// The first-person eye's lens (000-APP-0190), last, while a fish's eye is looked out of.
pub const LENS_ROW: usize = STEER_ROW + STEER_ROWS.len();
const ICON_LABEL: &str = "Icon fade";
// The caps on the fish offered: auto (the density's own number), then none to all.
const CAPS: [Option<u8>; 11] = [None, Some(0), Some(1), Some(2), Some(4), Some(8), Some(12), Some(16), Some(20), Some(24), Some(32)];
/// The background's rows page `page` shows, by number, in order (100005-APP-0214): over the picture, the time and the
/// computer's numbers; the picture, what it is and how it looks (the aquarium's fish, light, colours and workload); its
/// motion, the pattern's pace and frames or the aquarium's camera, frames, intelligence and tilt, and the eye's lens while
/// a fish's eye is looked out of (000-APP-0190). None on another page.
pub fn page_rows(config: &Config, page: usize) -> Vec<usize> {
    let aquarium = config.picture == Picture::Aquarium;
    match page {
        TIME => (6..=17).collect(),
        PICTURE if aquarium => Vec::from([0, 3, 4, WATER_ROW, SAND_ROW, PALETTE_ROW, WORK_ROW, BEAMS_ROW, DETAIL_ROW, ICON_ROW]),
        PICTURE => Vec::from([0, FILE, 2, 4, 5, ICON_ROW]),
        MOTION if aquarium => {
            let mut rows = Vec::from([1, 2, 5, FRAMES_ROW, MIND_ROW, BRAIN_ROW, RATE_ROW, BUDGET_ROW, STEER_ROW, SWIM_ROW, HORIZON_ROW]);
            if config.aquarium.motion.turns() { rows.push(LENS_ROW); }
            rows
        }
        MOTION => Vec::from([3, FRAMES_ROW]),
        _ => Vec::new(),
    }
}
/// How many rows page `page` shows.
pub fn row_count(config: &Config, page: usize) -> usize { page_rows(config, page).len() }
// Row `row`'s place on page `page`: the first when it is not there.
fn place_of_row(config: &Config, page: usize, row: usize) -> usize { page_rows(config, page).iter().position(|&r| r == row).unwrap_or(0) }
/// The first row page `page` shows with row `row` chosen: it holds `ROWS.len()` rows, scrolling down to it.
pub fn first_row(config: &Config, page: usize, row: usize) -> usize { first_row_in(config, page, row, ROWS.len()) }

/// The same in a page that holds `shown` rows (a short screen, 100005-APP-0204): a place on the page.
pub fn first_row_in(config: &Config, page: usize, row: usize, shown: usize) -> usize { place_of_row(config, page, row).saturating_sub(shown.max(1) - 1) }
// Whether row `row` is one of the aquarium's on its page.
fn scene_row(config: &Config, row: usize) -> bool {
    config.picture == Picture::Aquarium && ((1..=5).contains(&row) || row == FRAMES_ROW || (WATER_ROW..LENS_ROW + usize::from(config.aquarium.motion.turns())).contains(&row))
}
// Whether the aquarium's Camera row chooses the fish the camera looks out of (`fish-eye`, 000-APP-0172).
fn follow_row(config: &Config, row: usize) -> bool { config.picture == Picture::Aquarium && row == 2 && config.aquarium.motion == aquarium::Motion::FishEye }
/// The background page's row `row` by its name as the page shows it.
pub fn row_name(config: &Config, row: usize) -> &'static str {
    if row == ICON_ROW { return ICON_LABEL; }
    if follow_row(config, row) { return "Follow"; }
    match row {
        1..=5 if config.picture == Picture::Aquarium => SCENE_ROWS[row - 1],
        FRAMES_ROW if config.picture == Picture::Aquarium => "Frames",
        WATER_ROW | SAND_ROW | PALETTE_ROW if config.picture == Picture::Aquarium => COLOUR_ROWS[row - WATER_ROW],
        LENS_ROW if config.picture == Picture::Aquarium && config.aquarium.motion.turns() => "Eye lens",
        STEER_ROW.. if config.picture == Picture::Aquarium => STEER_ROWS.get(row - STEER_ROW).copied().unwrap_or(""),
        WORK_ROW.. if config.picture == Picture::Aquarium => WORK_ROWS.get(row - WORK_ROW).copied().unwrap_or(""),
        MIND_ROW.. if config.picture == Picture::Aquarium => MIND_ROWS.get(row - MIND_ROW).copied().unwrap_or(""),
        _ => ROWS.get(row).copied().unwrap_or(""),
    }
}

// The fish followed after `follow` a step on: `auto` before the live fish's numbers, in order, and after them again;
// a number no fish has between those it falls between (000-APP-0172).
fn next_follow(follow: aquarium::Follow, tags: &[u32], step: i32) -> aquarium::Follow {
    use aquarium::Follow::{Auto, Number};
    let found = match (follow, step < 0) {
        (Auto, false) => tags.first().copied(),
        (Auto, true) => tags.last().copied(),
        (Number(n), false) => tags.iter().copied().find(|&t| t > n),
        (Number(n), true) => tags.iter().copied().rev().find(|&t| t < n),
    };
    found.map_or(Auto, Number)
}
const PLACES: [Place; 5] = [Place::TopLeft, Place::TopRight, Place::Center, Place::BottomLeft, Place::BottomRight];
// The speeds offered; the percentages go in fives.
const SPEEDS: [u8; 10] = [1, 2, 3, 5, 8, 10, 15, 20, 30, 50];
/// The keyboard page (000-APP-0048) and its rows: the layout and what switches it, set at once through the shell
/// (`shell.wit` 1.10); the values in `keyboard.wit`'s order.
pub const KEYBOARD: usize = 3;
pub const KEYBOARD_ROWS: [&str; 2] = ["Layout", "Switch"];
pub const LAYOUTS: [&str; 2] = ["US (QWERTY)", "Russian (ЙЦУКЕН)"];
pub const SWITCHES: [&str; 5] = ["Ctrl+Shift or Alt+Shift", "Ctrl+Shift", "Alt+Shift", "Caps Lock", "none"];
/// The date and time page, and its rows: the fields, then the button.
pub const DATE: usize = 4;
/// The screen page and its rows: wm's scale, the pointer's size and its colour (000-APP-0061), the first screen's mode
/// from the next start (000-APP-0111), whether the shell starts wm at each boot (000-APP-0178); below them, on a desk
/// of several screens, a row for where each after the first stands (177-APP-0094), `PLACE_ROWS` named by its order.
pub const SCREEN: usize = 7;
pub const SCREEN_ROWS: [&str; 7] = ["Scale", "Pointer", "Colour", "Mode", "At boot", "Touch", "Safe area"];
/// The screen page's row of `desktop` in data/wm.conf (000-APP-0178).
pub const DESKTOP_ROW: usize = 4;
/// The screen page's row of `touch` (100005-APP-0197).
pub const TOUCH_ROW: usize = 5;
/// The screen page's row that keeps wm clear of the notch and the rounded corners, or not (100005-APP-0198).
pub const SAFE_ROW: usize = 6;
pub const PLACE_ROWS: [&str; 7] = ["Screen 2", "Screen 3", "Screen 4", "Screen 5", "Screen 6", "Screen 7", "Screen 8"];
/// The sides and edges of the shell's `screen place NAME SIDE OTHER start|end` (display.wit 1.7's `place`).
pub const SIDES: [&str; 4] = ["right-of", "left-of", "below", "above"];
pub const ALIGNS: [&str; 2] = ["start", "end"];

/// A screen of the desk as the screen page shows it (177-APP-0094): its name (`HDMI-A-1`) and its rectangle in pixels
/// on the desk; the first screen first, as wm lays the desk out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeskScreen { pub name: String, pub x: usize, pub y: usize, pub width: usize, pub height: usize }

/// The first screen's modes as the loader handed them over (handoff 46, 000-APP-0111): those the firmware lists, the
/// one in use, and the one the loader takes at the next start as data/displays.txt asks (None: its own choice, auto).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenModes { pub listed: Vec<(u16, u16)>, pub now: (u16, u16), pub next: Option<(u16, u16)> }

impl ScreenModes {
    /// From the handoff's words (`width << 16 | height`), the framebuffer's size and data/displays.txt: its last
    /// `mode first WIDTHxHEIGHT|auto` line, as the loader reads it; a mode not listed leaves the loader its own choice.
    pub fn new(words: &[u32], now: (usize, usize), file: &str) -> Self {
        let listed: Vec<(u16, u16)> = words.iter().map(|&w| ((w >> 16) as u16, w as u16)).collect();
        let mut next = None;
        for line in file.lines() {
            let words: Vec<&str> = line.split_ascii_whitespace().collect();
            let [mode, first, size] = words.as_slice() else { continue };
            if !mode.eq_ignore_ascii_case("mode") || !first.eq_ignore_ascii_case("first") { continue; }
            if size.eq_ignore_ascii_case("auto") { next = None; } else if let Some(wh) = mode_size(size) { next = Some(wh); }
        }
        Self { next: next.filter(|m| listed.contains(m)), listed, now: (now.0.min(65535) as u16, now.1.min(65535) as u16) }
    }
}

// `1024x768` in any case: both sides 1 to 65535.
fn mode_size(word: &str) -> Option<(u16, u16)> {
    let (w, h) = word.split_once(['x', 'X'])?;
    let (w, h) = (w.parse::<u16>().ok()?, h.parse::<u16>().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// A mode as the shell's `screen mode` takes it, or `auto`.
pub fn mode_text(mode: Option<(u16, u16)>) -> String { mode.map_or(String::from("auto"), |(w, h)| format!("{}x{}", w, h)) }

/// Where screen `i` of `screens` stands, read from the rectangles: (side, the earlier screen it stands against, edge),
/// indices in `SIDES`, `screens` and `ALIGNS`; the screen before it is tried first. None when it shares no earlier
/// screen's edge at either end, as the compositor lays nothing so.
pub fn place_of(screens: &[DeskScreen], i: usize) -> Option<(usize, usize, usize)> {
    let s = screens.get(i)?;
    (0..i.min(screens.len())).rev().find_map(|j| {
        let o = &screens[j];
        let rows = s.y < o.y + o.height && o.y < s.y + s.height;
        let cols = s.x < o.x + o.width && o.x < s.x + s.width;
        let side = if rows && s.x == o.x + o.width { 0 } else if rows && s.x + s.width == o.x { 1 } else if cols && s.y == o.y + o.height { 2 } else if cols && s.y + s.height == o.y { 3 } else { return None };
        let (start, end) = if side < 2 { (s.y == o.y, s.y + s.height == o.y + o.height) } else { (s.x == o.x, s.x + s.width == o.x + o.width) };
        if start { Some((side, j, 0)) } else if end { Some((side, j, 1)) } else { None }
    })
}

/// A place as the screen page says it: `right-of DP-2 at its top`.
pub fn place_text(screens: &[DeskScreen], (side, other, align): (usize, usize, usize)) -> String {
    let edge = match (side < 2, align) { (true, 0) => "top", (true, _) => "bottom", (false, 0) => "left", (false, _) => "right" };
    format!("{} {} at its {}", SIDES[side], screens.get(other).map_or("?", |s| s.name.as_str()), edge)
}
/// The network page (550-APP-0033) and its rows: a name, what Enter starts, and what it is for.
pub const NETWORK: usize = 5;
/// The sound page (000-APP-0076, 000-APP-0077) and its rows: the levels, set at once through the shell's `volume` and
/// `mic`, which keep them in data/sound.conf.
pub const SOUND: usize = 6;
pub const SOUND_ROWS: [&str; 4] = ["Volume", "Muted", "Microphone", "Boost"];
/// A slider's step, in per cent.
pub const SOUND_STEP: u8 = 5;

/// The levels as the shell's `volume` and `mic` print them: per cent, mute and boost (None: the device has none), and
/// their two lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound { pub volume: u8, pub muted: bool, pub gain: u8, pub boost: Option<bool>, pub lines: [String; 2] }

// `text` in lines of at most `width` characters, broken at spaces.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let (mut lines, mut line) = (Vec::new(), String::new());
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width { lines.push(core::mem::take(&mut line)); }
        if !line.is_empty() { line.push(' '); }
        line.push_str(word);
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

/// What the sound page says of its meter: the microphone is a sensor of the user's surroundings (MC-11.4).
pub const METER_NOTE: &str = "The microphone records only while this page is open.";

/// The meter's line: half a second's peak and RMS and the noise floor, in dBFS as `hear` gives them (000-APP-0053).
pub fn meter_line(peak: i32, rms: i32, floor: i32) -> String {
    format!("Microphone: peak {} dBFS, RMS {} dBFS; noise floor {} dBFS", peak, rms, floor)
}

/// The levels from `volume`'s and `mic`'s lines (`VOLUME 51 % (…), NOT MUTED`, `MIC 60 % (…), BOOST OFF (+20.00 DB)`);
/// None for lines that are not theirs (an error's).
pub fn sound(volume: &str, mic: &str) -> Option<Sound> {
    let percent = |line: &str, word: &str| line.strip_prefix(word)?.split_whitespace().next()?.parse::<u8>().ok().filter(|&p| p <= 100);
    let (v, g) = (percent(volume, "VOLUME ")?, percent(mic, "MIC ")?);
    let boost = if mic.contains("NO BOOST") { None } else if mic.contains("BOOST ON") { Some(true) } else if mic.contains("BOOST OFF") { Some(false) } else { return None };
    Some(Sound { volume: v, muted: volume.ends_with("), MUTED") || volume.contains("), MUTED;"), gain: g, boost, lines: [String::from(volume), String::from(mic)] })
}
pub const NETWORK_ROWS: [(&str, &str, &str); 6] = [
    ("Wi-Fi", "wifi", "the networks around; join one"),
    ("Country", "wifi --countries", "the radio's country, its channels"),
    ("Addresses", "console ip", "address, gateway, DNS server"),
    ("Cards", "console net", "MAC address, link, counters"),
    ("Flow grants", "console netgrants", "what each program may reach"),
    ("Policy", "console netpolicy", "its lines; a change asks first"),
];
/// The network page's last row, after the others: the machine's name, typed and set through the shell (000-APP-0123).
pub const NAME_ROW: usize = NETWORK_ROWS.len();
pub const CLOCK_ROWS: [&str; 8] = ["Year", "Month", "Day", "Hours", "Minutes", "Seconds", "Time zone", "Set the clock"];
const ZONE: usize = 6;
const SET: usize = 7;
// The zone row's step and ends, in minutes east of UTC (000-APP-0099); others, as UTC+05:45, through `date zone`.
const ZONE_STEP: i32 = 30;
const ZONE_ENDS: (i32, i32) = (-12 * 60, 14 * 60);
// Each field's range and digits.
const FIELDS: [(u32, u32, u32); 6] = [(2000, 2099, 4), (1, 12, 2), (1, 31, 2), (0, 23, 2), (0, 59, 2), (0, 59, 2)];
const WIDTH: usize = 84;
const HEIGHT: usize = 23;
const LIST: usize = 17; // the pages' column
/// How far along a row the button or the finger goes, held, to step its value: a swipe, in cells (100005-APP-0208).
pub const SWIPE: usize = 3;
/// The grid's rows Settings leaves to the top bar and the status line.
const BARS: usize = 3;
/// The least Settings reflows into (100005-APP-0204): a page's name and value side by side, the pages' list, a few rows.
pub const LEAST: (usize, usize) = (40, 17);

/// Where Settings' parts are on a grid of `screen` cells (100005-APP-0204). Where 84 columns fit, the pages' list stands
/// beside the page in 84 × 23 as before, lower when the grid is short (the page then scrolls). On a narrower grid the
/// window takes its width and the list stands above the page, in two columns where they fit, with two lines of keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout { pub window: Rect, pub pages: Rect, pub columns: usize, pub page: Rect, pub help: Rect, pub stacked: bool }

pub fn layout(screen: (usize, usize)) -> Layout {
    let room = (screen.0, screen.1.saturating_sub(BARS).max(LEAST.1.min(screen.1)));
    let stacked = room.0 < WIDTH;
    let columns = if stacked && room.0 >= 2 * (LIST - 1) + 2 { 2 } else { 1 };
    let listed = if stacked { PAGES.len().div_ceil(columns) } else { 0 };
    let keys = if stacked { 2 } else { 1 };
    // Stacked: the list, its rule, a second line of keys and a line for the message beside the page's own rows.
    let height = if stacked { HEIGHT + listed + 1 + 1 + 1 } else { HEIGHT };
    let window = Rect::new(0, 0, screen.0, screen.1).centered(WIDTH, height.min(room.1));
    let inner = window.inner();
    let help = Rect::new(inner.x + 1, inner.bottom().saturating_sub(keys), inner.w.saturating_sub(2), keys);
    if !stacked {
        let page = Rect::new(inner.x + LIST + 1, inner.y, inner.w.saturating_sub(LIST + 2), inner.h.saturating_sub(keys));
        return Layout { window, pages: Rect::new(inner.x, inner.y, LIST - 1, inner.h), columns, page, help, stacked };
    }
    let page = Rect::new(inner.x + 1, inner.y + listed + 1, inner.w.saturating_sub(2), inner.h.saturating_sub(listed + 1 + keys));
    Layout { window, pages: Rect::new(inner.x, inner.y, inner.w, listed), columns, page, help, stacked }
}

impl Layout {
    /// Where page `i`'s name is: its first cell and width. Beside the page, under the background's heading first.
    pub fn page_at(&self, i: usize) -> (usize, usize, usize) {
        if !self.stacked { return (self.pages.x, self.pages.y + 1 + i, self.pages.w); }
        // Invert page_of even when the last column is one cell shorter.
        let col = i % self.columns;
        let start = (col * self.pages.w).div_ceil(self.columns);
        let end = ((col + 1) * self.pages.w).div_ceil(self.columns);
        (self.pages.x + start, self.pages.y + i / self.columns, end - start)
    }
    /// The whole button closes Settings or returns from the picture browser.
    pub fn dismiss(&self) -> Rect {
        let w = self.help.w.min(10);
        Rect::new(self.help.right() - w, self.help.y, w, self.help.h)
    }
    /// Where the background's heading is beside the page: its first cell and width (100005-APP-0214); None above it, where
    /// the list has no room for it.
    pub fn heading_at(&self) -> Option<(usize, usize, usize)> { (!self.stacked).then_some((self.pages.x, self.pages.y, self.pages.w)) }
    /// The page whose name is at cell (x, y); the heading's, the picture's.
    pub fn page_of(&self, x: usize, y: usize) -> Option<usize> {
        if !self.pages.contains(x, y) { return None; }
        if !self.stacked { return (y - self.pages.y).checked_sub(1).map_or(Some(PICTURE), |i| (i < PAGES.len()).then_some(i)); }
        let i = (y - self.pages.y) * self.columns + (x - self.pages.x) * self.columns / self.pages.w.max(1);
        (i < PAGES.len()).then_some(i)
    }
    /// The background page's rows shown at once: its title line aside (its message goes on the line after them, where
    /// there is one).
    pub fn rows_shown(&self) -> usize { self.page.h.saturating_sub(1).clamp(1, ROWS.len()) }
}

// Text on a page that stops at its last line: a line below it is not drawn over the keys' line.
struct Clip { bottom: usize }

impl Clip {
    fn text_max(&self, grid: &mut Grid, x: usize, y: usize, text: &str, w: usize, style: crate::tui::Style) { if y < self.bottom { grid.text_max(x, y, text, w, style); } }
    fn text_padded(&self, grid: &mut Grid, x: usize, y: usize, text: &str, w: usize, style: crate::tui::Style) { if y < self.bottom { grid.text_padded(x, y, text, w, style); } }
    // Each of `lines` broken to `w` at spaces; the line after them.
    fn notes(&self, grid: &mut Grid, x: usize, y: usize, lines: &[&str], w: usize, style: crate::tui::Style) -> usize {
        let mut at = y;
        for line in lines { for part in wrapped(line, w) { self.text_max(grid, x, at, &part, w, style); at += 1; } }
        at
    }
}

/// The window's state: the page, the row on it, whether the keys move in the pages' list, and the image's file as typed.
/// On the date and time page: the clock as last read (`now`: year, month, day; seconds since midnight), the fields
/// being set, whether the user changed them, digits being typed, its row, and whether `wm` holds the shell's commands
/// (`shell`), through which the clock is set, and the zone it shows (`zone`, minutes east of UTC). On the screen page: its row, the screen in pixels and wm's scale in use.
/// `message`: a line about the last try on any page.
pub struct Settings {
    pub page: usize, pub row: usize, pub on_pages: bool, pub file: InputLine, screen: (usize, usize),
    pub now: Option<((u32, u32, u32), u32)>, pub fields: [u32; 6], pub edited: bool, typed: Option<(u32, u32)>, pub clock_row: usize, pub zone: i32,
    pub message: Option<String>, pub shell: bool, pub screen_row: usize, pub pixels: (usize, usize), pub scale: u16, pub net_row: usize,
    /// The aquarium's fish followed and every live fish's number, as wm last logged them (000-APP-0172), and whether
    /// a tilt sensor spoke (100005-APP-0206).
    pub fish: (Option<u32>, Vec<u32>), pub tilt: bool,
    /// On the keyboard page: the layout and switch as the shell last answered (indices in `LAYOUTS` and `SWITCHES`;
    /// None: not read), and its row.
    pub keymap: Option<(usize, usize)>, pub key_row: usize,
    /// On the sound page: the levels as the shell last answered (None: not read), the shell's line when it gave none
    /// (no device), and its row.
    pub sound: Option<Sound>, pub sound_note: Option<String>, pub sound_row: usize,
    /// On the sound page: the microphone's meter while wm records for it, or why it does not (000-APP-0077); None: off.
    pub meter: Option<String>,
    /// The picture's file chosen by browsing (000-APP-0072), and how a directory is read: its entries (name, directory).
    pub browser: Option<Browser>, pub lister: Lister,
    /// On the network page: the Wi-Fi station's country as `wm` last read it through its client (550-APP-0082); None:
    /// not read, or no station.
    pub country: Option<WifiCountry>,
    /// On the network page: the shell's line on the proxy-only mode, as `netpolicy` last said it (104000-APP-0183); None:
    /// not read.
    pub proxy: Option<String>,
    /// The machine's name as the shell last answered it (000-APP-0123; None: not read), and the name being typed.
    pub machine: Option<String>, pub hostname: InputLine,
    /// On the screen page: the desk's screens as wm last laid them out (177-APP-0094; one or none: no place rows), and
    /// the place asked for each since, as an index of its choices, until the screens are read again.
    pub desk: Vec<DeskScreen>, pub asked: Vec<Option<usize>>, pub modes: ScreenModes,
    /// The screen's own panel in pixels, unturned (BootInfo's), from which `touch = auto` decides (100005-APP-0197).
    pub native: (usize, usize),
    /// Where the button or the finger went down, until it comes up: a click or a swipe (100005-APP-0208).
    press: Option<(usize, usize)>,
    /// The background page's first row shown, where a finger scrolled it (100005-APP-0211); None: the rows follow the
    /// chosen one.
    pub scroll: Option<usize>,
}

/// Where the station's country came from (wifi.wit 1.2): not known yet; the user's choice; announced by `announced` of
/// the `heard` access points that named a country; `00`, as none was chosen and none the catalogue has was announced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin { None, Chosen, Detected { announced: u8, heard: u8 }, World }

/// The station's country as the network page shows it: the code applied (empty: none), the one asked for whose limits
/// the radio refused (empty: none), whether the station has a catalogue, and where the country applied came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiCountry { pub applied: String, pub refused: String, pub catalogue: bool, pub origin: Origin }

/// The network page's line on the country: what applies and why, so that none reads as silence (the maintainer,
/// 2026-11-04); `wifi country` says it in full.
pub fn country_line(country: Option<&WifiCountry>) -> String {
    let Some(c) = country else { return String::from("Country: no station to ask (wifi --demo shows the program)") };
    match c.origin {
        _ if !c.catalogue => String::from("Country: none, as the station has no catalogue"),
        _ if !c.refused.is_empty() => format!("Country: {} refused by the radio, none applied", c.refused),
        Origin::Chosen => format!("Country: {}, chosen", c.applied),
        Origin::Detected { announced, heard } => format!("Country: {}, announced by {} of {} access points", c.applied, announced, heard),
        Origin::World => String::from("Country: 00, every country's rules: none chosen or announced"),
        Origin::None if c.applied.is_empty() => String::from("Country: none yet, listening for the access points' country"),
        Origin::None => format!("Country: {}", c.applied),
    }
}

/// Reads a directory: its entries' names and whether each is a directory, or why not.
pub type Lister = fn(&str) -> Result<Vec<(String, bool)>, String>;

/// No files to read (the default; `wm` gives the file system's).
pub fn no_files(_: &str) -> Result<Vec<(String, bool)>, String> { Err(String::from("no files")) }

/// The pictures `wm` reads (000-APP-0050).
pub const PICTURES: [&str; 6] = ["bmp", "png", "gif", "webp", "jpg", "jpeg"];

/// Browsing for the picture (000-APP-0072): a directory (`""` the boot disk's root, `ram:`, `data/x`), its directories
/// and pictures, the one chosen, and why it could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
/// `why`: what made Settings offer the choice instead of taking the file typed (it is the picture already, or cannot be
/// shown).
pub struct Browser { pub dir: String, pub entries: Vec<(String, bool)>, pub selected: usize, pub problem: Option<String>, pub why: Option<String> }

impl Browser {
    /// `dir` read through `lister`: `..` first below a root, then its directories and its pictures, each sorted; the
    /// boot disk's root lists the RAM disk too.
    pub fn open(dir: &str, lister: Lister) -> Self {
        let mut entries = Vec::new();
        let root = dir.is_empty() || dir.ends_with(':');
        if !root { entries.push((String::from(".."), true)); }
        let mut problem = None;
        match lister(dir) {
            Ok(found) => {
                let mut dirs: Vec<String> = found.iter().filter(|e| e.1 && e.0 != "." && e.0 != "..").map(|e| e.0.clone()).collect();
                let picture = |n: &str| n.rsplit_once('.').is_some_and(|(_, ext)| PICTURES.iter().any(|p| p.eq_ignore_ascii_case(ext)));
                let mut files: Vec<String> = found.iter().filter(|e| !e.1 && picture(&e.0)).map(|e| e.0.clone()).collect();
                dirs.sort_by_key(|n| n.to_lowercase());
                files.sort_by_key(|n| n.to_lowercase());
                entries.extend(dirs.into_iter().map(|d| (d, true)));
                entries.extend(files.into_iter().map(|f| (f, false)));
            }
            Err(why) => problem = Some(why),
        }
        if dir.is_empty() { entries.push((String::from("ram:"), true)); }
        Self { dir: String::from(dir), entries, selected: 0, problem, why: None }
    }
    /// The path of entry `name` here.
    pub fn path(&self, name: &str) -> String {
        if name.ends_with(':') { return String::from(name); }
        if self.dir.is_empty() || self.dir.ends_with(':') { format!("{}{}", self.dir, name) } else { format!("{}/{}", self.dir, name) }
    }
    /// The directory above.
    pub fn up(&self) -> String {
        match self.dir.rfind('/') { Some(i) => String::from(&self.dir[..i]), None => match self.dir.find(':') { Some(i) if i + 1 < self.dir.len() => String::from(&self.dir[..=i]), _ => String::new() } }
    }
}

/// What a key or a click did.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome { Stay, Close, Changed(Config), SetClock { date: u32, seconds: u32 }, SetZone { west: bool, minutes: u32 }, SetKeymap { layout: usize, switch: usize }, Run(String), SetHostname(String), Level(String), Screen(String) }

/// A zone's name: `UTC`, `UTC+03:00`, `UTC-05:30`.
pub fn zone_name(minutes: i32) -> String {
    if minutes == 0 { return String::from("UTC"); }
    let m = minutes.unsigned_abs();
    format!("UTC{}{:02}:{:02}", if minutes < 0 { '-' } else { '+' }, m / 60, m % 60)
}

/// Days since 2000-01-01 of a date from 2000 to 2099; None for a day the month does not have.
pub fn days(year: u32, month: u32, day: u32) -> Option<u32> {
    if !(2000..=2099).contains(&year) || !(1..=12).contains(&month) { return None; }
    let leap = year % 4 == 0; // 2000 is one too, and 2100 is past the range
    let lengths = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if day == 0 || day > lengths[month as usize - 1] { return None; }
    let years = year - 2000;
    let before = years * 365 + years.div_ceil(4);
    Some(before + lengths[..month as usize - 1].iter().sum::<u32>() + day - 1)
}

impl Settings {
    /// For a screen of `screen` cells; the image file starts as the configuration names it.
    pub fn new(config: &Config, screen: (usize, usize)) -> Self {
        let mut file = InputLine::new();
        if let Some(name) = config.picture.file() { for ch in name.chars() { file.insert(ch); } }
        Self { page: PICTURE, row: 0, on_pages: true, file, screen, now: None, fields: [2026, 1, 1, 0, 0, 0], edited: false, typed: None, clock_row: 0, zone: 0, message: None, shell: false,
               screen_row: 0, pixels: (screen.0 * 8, screen.1 * 16), scale: 100, net_row: 0, keymap: None, key_row: 0, sound: None, sound_note: None, sound_row: 0, meter: None, browser: None, lister: no_files, country: None, proxy: None, machine: None, hostname: InputLine::new(), fish: (None, Vec::new()), tilt: false, desk: Vec::new(), asked: Vec::new(), modes: ScreenModes::default(), native: (screen.0 * 8, screen.1 * 16), press: None, scroll: None }
    }

    /// The grid became `screen` cells at `scale` (000-APP-0061): the window is centred on it anew.
    pub fn resize(&mut self, screen: (usize, usize), scale: u16) { (self.screen, self.scale) = (screen, scale); }

    /// The desk's screens as wm laid them out (177-APP-0094): the places asked before are forgotten, the rectangles say
    /// where each stands now.
    pub fn set_desk(&mut self, desk: Vec<DeskScreen>) {
        self.asked = alloc::vec![None; desk.len()];
        self.desk = desk;
        self.screen_row = self.screen_row.min(self.screen_count() - 1);
    }

    /// The screen page's row chosen, by name (`Scale`, `Screen 2`).
    pub fn screen_row_name(&self) -> &'static str { SCREEN_ROWS.get(self.screen_row).or_else(|| PLACE_ROWS.get(self.screen_row - SCREEN_ROWS.len())).copied().unwrap_or("") }

    /// The screen page's rows: its own, and a place for each screen after the first (at most `PLACE_ROWS`).
    pub fn screen_count(&self) -> usize { SCREEN_ROWS.len() + self.desk.len().saturating_sub(1).min(PLACE_ROWS.len()) }

    // Screen `i`'s place as the page shows it: the one asked for since the screens were read, else the rectangles'.
    fn place_now(&self, i: usize) -> Option<usize> {
        self.asked.get(i).copied().flatten().or_else(|| place_of(&self.desk, i).map(|(side, other, align)| other * 8 + side * 2 + align))
    }

    // Screen `i`'s place stepped by `step` through its choices (each earlier screen, each side, each edge; round): the
    // shell's line that sets it, which keeps it in data/displays.txt.
    fn place_step(&mut self, i: usize, step: i32) -> Outcome {
        if !self.shell { self.message = Some(String::from("Placing a screen needs the shell's commands, which wm does not hold")); return Outcome::Stay; }
        let count = 8 * i;
        let next = match self.place_now(i) { Some(at) if step < 0 => (at + count - 1) % count, Some(at) => (at + 1) % count, None if step < 0 => count - 1, None => 0 };
        let (other, side, align) = (next / 8, next % 8 / 2, next % 2);
        if let Some(asked) = self.asked.get_mut(i) { *asked = Some(next); }
        self.message = None;
        Outcome::Screen(format!("screen place {} {} {} {}", self.desk[i].name, SIDES[side], self.desk[other].name, ALIGNS[align]))
    }

    // The first screen's mode at the next start stepped by `step` through auto and the modes listed (round): the shell's
    // line that keeps it in data/displays.txt for the loader.
    fn mode_step(&mut self, step: i32) -> Outcome {
        if !self.shell { self.message = Some(String::from("Choosing the mode needs the shell's commands, which wm does not hold")); return Outcome::Stay; }
        if self.modes.listed.is_empty() { self.message = Some(String::from("The loader listed no modes: none can be chosen here")); return Outcome::Stay; }
        let choices: Vec<Option<(u16, u16)>> = core::iter::once(None).chain(self.modes.listed.iter().copied().map(Some)).collect();
        let at = choices.iter().position(|&c| c == self.modes.next).unwrap_or(0);
        let next = choices[if step < 0 { (at + choices.len() - 1) % choices.len() } else { (at + 1) % choices.len() }];
        (self.modes.next, self.message) = (next, None);
        Outcome::Screen(format!("screen mode {}", mode_text(next)))
    }

    /// The scale's choices on this screen: auto, then each scale offered (`crate::scale::offered`).
    pub fn scales(&self) -> Vec<Option<u16>> { core::iter::once(None).chain(crate::scale::offered(self.pixels).map(Some)).collect() }

    // The configuration with the scale stepped by `step` (+1, -1; 0 on, back to auto after the last).
    fn rescaled(&self, config: &Config, step: i32) -> Option<Config> {
        let choices = self.scales();
        let at = choices.iter().position(|&c| c == config.scale).unwrap_or(0);
        let next = if step < 0 { (at + choices.len() - 1) % choices.len() } else { (at + 1) % choices.len() };
        (choices.len() > 1).then(|| Config { scale: choices[next], ..config.clone() })
    }

    // The screen page's value as shown: auto with what it picks here, or the percentage chosen.
    fn scale_text(&self, chosen: Option<u16>) -> String {
        match chosen { None => format!("auto ({}%)", crate::scale::auto(self.pixels)), Some(s) => format!("{}%", s) }
    }

    // The screen page's row `row` stepped by `step` (+1, -1; each goes round): the configuration changed, or a line
    // saying why it stays.
    fn screen_step(&mut self, config: &Config, row: usize, step: i32) -> Outcome {
        if row >= SCREEN_ROWS.len() { return self.place_step(row - SCREEN_ROWS.len() + 1, step); }
        if row == 3 { return self.mode_step(step); }
        let round = |at: usize, len: usize| if step < 0 { (at + len - 1) % len } else { (at + 1) % len };
        let changed = match row {
            0 => self.rescaled(config, step),
            1 => {
                let sizes: Vec<Option<u16>> = core::iter::once(None).chain(crate::pointer::SIZES.into_iter().map(Some)).chain(core::iter::once(Some(crate::pointer::NONE))).collect();
                let at = sizes.iter().position(|&s| s == config.pointer).unwrap_or(0);
                Some(Config { pointer: sizes[round(at, sizes.len())], ..config.clone() })
            }
            DESKTOP_ROW => Some(Config { desktop: !config.desktop, ..config.clone() }),
            SAFE_ROW => Some(Config { safe_area: !config.safe_area, ..config.clone() }),
            TOUCH_ROW => {
                let at = crate::launcher::TOUCHES.iter().position(|t| t.1 == config.touch).unwrap_or(0);
                Some(Config { touch: crate::launcher::TOUCHES[round(at, crate::launcher::TOUCHES.len())].1, ..config.clone() })
            }
            _ => Some(Config { pointer_colour: round(config.pointer_colour, crate::pointer::COLOURS.len()), ..config.clone() }),
        };
        match changed {
            Some(c) => { self.message = None; Outcome::Changed(c) }
            None => { self.message = Some(String::from("This screen offers 100% alone: larger scales leave too few cells for Settings")); Outcome::Stay }
        }
    }

    /// The screen page's lines as shown: each row's name and value.
    pub fn screen_rows(&self, config: &Config) -> Vec<(&'static str, String)> {
        let pointer = match config.pointer { None => format!("auto ({}%)", self.scale), Some(crate::pointer::NONE) => String::from("none"), Some(s) => format!("{}%", s) };
        let colour = crate::pointer::COLOURS.get(config.pointer_colour).map_or("white", |c| c.0);
        let mut rows = Vec::from([(SCREEN_ROWS[0], format!("< {} >", self.scale_text(config.scale))), (SCREEN_ROWS[1], format!("< {} >", pointer)),
                   (SCREEN_ROWS[2], format!("< {} >", colour)), (SCREEN_ROWS[3], format!("< {} > now {}", mode_text(self.modes.next), mode_text(Some(self.modes.now)))),
                   (SCREEN_ROWS[DESKTOP_ROW], String::from(if config.desktop { "[x]  wm, started by the shell after autorun.msh" } else { "[ ]  the shell's prompt; wm when typed" })),
                   (SCREEN_ROWS[TOUCH_ROW], format!("< {} > {}", crate::launcher::TOUCHES.iter().find(|t| t.1 == config.touch).map_or("auto", |t| t.0),
                                                     if crate::launcher::touch_on(config.touch, self.native) { "on: the launcher's icon, large targets" } else { "off" })),
                   (SCREEN_ROWS[SAFE_ROW], match (config.safe_area, config.safe_insets) {
                       (false, _) => String::from("[ ]  the whole screen"),
                       (true, None) => String::from("[x]  clear of the board's notch and corners"),
                       (true, Some(e)) => format!("[x]  clear of {} {} {} {} px, corners {} (wm.conf)", e[0], e[1], e[2], e[3], e[4]),
                   })]);
        for (i, name) in (1..self.desk.len()).zip(PLACE_ROWS) {
            let at = self.place_now(i).map(|at| (at % 8 / 2, at / 8, at % 2));
            rows.push((name, format!("{} < {} >", self.desk[i].name, at.map_or(String::from("where the desk put it"), |p| place_text(&self.desk, p)))));
        }
        rows
    }

    /// The clock as `wm` read it: the fields follow it until the user changes one.
    pub fn set_now(&mut self, date: Option<(u32, u32, u32)>, seconds: Option<usize>) {
        self.now = date.zip(seconds).map(|(d, s)| (d, s as u32));
        if let (Some(((y, mo, d), s)), false) = (self.now, self.edited) { self.fields = [y, mo, d, s / 3600, s / 60 % 60, s % 60]; }
    }

    // A key on the date and time page.
    fn clock_key(&mut self, key: Key) -> Outcome {
        let row = self.clock_row;
        match key.code() {
            Code::Up => { self.clock_row = row.saturating_sub(1); self.typed = None; }
            Code::Down => { self.clock_row = (row + 1).min(SET); self.typed = None; }
            // The zone at once, as the screen page's rows (000-APP-0099).
            Code::Left | Code::Right => return self.clock_step(if key.code() == Code::Right { 1 } else { -1 }),
            Code::Char if row < ZONE && key.char().is_some_and(|c| c.is_ascii_digit()) => {
                // Digits replace the field as they are typed; the field's last digit ends it.
                let digit = key.char().and_then(|c| c.to_digit(10)).unwrap_or(0);
                let (value, count) = self.typed.unwrap_or((0, 0));
                let (value, count) = (value * 10 + digit, count + 1);
                self.fields[row] = value;
                self.typed = (count < FIELDS[row].2).then_some((value, count));
                (self.edited, self.message) = (true, None);
            }
            Code::Enter => return self.set(),
            Code::Char if key.char() == Some(' ') => return self.set(),
            _ => {}
        }
        Outcome::Stay
    }

    // The date page's row `row` as shown after its name: a field or the zone between its arrows.
    fn clock_value(&self, row: usize) -> String {
        if row == ZONE { format!("< {} >  at once; the RTC keeps UTC", zone_name(self.zone)) } else { format!("< {:0width$} >", self.fields[row.min(ZONE - 1)], width = FIELDS[row.min(ZONE - 1)].2 as usize) }
    }

    // ← → on the date page's row: a field one on or back around its ends; the zone set through the shell at once.
    fn clock_step(&mut self, step: i32) -> Outcome {
        let row = self.clock_row;
        if row == ZONE { return self.zone_step(if step > 0 { ZONE_STEP } else { -ZONE_STEP }); }
        if row < ZONE {
            let (lo, hi, _) = FIELDS[row];
            let v = self.fields[row];
            self.fields[row] = if step > 0 { if v >= hi { lo } else { v + 1 } } else if v <= lo { hi } else { v - 1 };
            (self.edited, self.typed, self.message) = (true, None, None);
        }
        Outcome::Stay
    }

    // ← →: the zone `by` minutes on, around its ends, set through the shell at once.
    fn zone_step(&mut self, by: i32) -> Outcome {
        self.typed = None;
        if !self.shell {
            self.message = Some(String::from("wm holds no shell's commands, so it cannot set the zone: date zone in the shell's window"));
            return Outcome::Stay;
        }
        let (west, east) = ZONE_ENDS;
        let next = self.zone + by;
        self.zone = if next > east { west } else if next < west { east } else { next };
        self.message = Some(format!("Setting the zone to {}", zone_name(self.zone)));
        Outcome::SetZone { west: self.zone < 0, minutes: self.zone.unsigned_abs() }
    }

    // Enter: the clock set to the fields, once they make a time and wm holds the shell's commands.
    fn set(&mut self) -> Outcome {
        self.typed = None;
        let [year, month, day, h, m, s] = self.fields;
        let Some(date) = days(year, month, day).filter(|_| h < 24 && m < 60 && s < 60) else {
            self.message = Some(format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} is not a time the clock takes", year, month, day, h, m, s));
            return Outcome::Stay;
        };
        if !self.shell {
            self.message = Some(String::from("wm holds no shell's commands, so it cannot set the clock: date set in the shell's window"));
            return Outcome::Stay;
        }
        self.message = Some(format!("Setting the clock to {:04}-{:02}-{:02} {:02}:{:02}:{:02}", year, month, day, h, m, s));
        self.edited = false;
        Outcome::SetClock { date, seconds: h * 3600 + m * 60 + s }
    }

    // The configuration with row `row` of the background page changed by `step`: +1 or -1 (numbers stop at their
    // ends), 0 toggled or cycled on (numbers back to the first after the last).
    fn change(&self, config: &Config, row: usize, step: i32) -> Option<Config> {
        let mut c = config.clone();
        if row == ICON_ROW {
            c.icon_transparency = next(&[0, 25, 50, 75, 100], c.icon_transparency, step);
            return (c != *config).then_some(c);
        }
        let file = String::from(self.file.as_str().trim());
        let cycle = |at: usize, len: usize| (at + if step < 0 { len - 1 } else { 1 }) % len;
        let fives: Vec<u8> = (0..=100).step_by(5).collect();
        let complexities: Vec<u8> = (COMPLEXITY.0..=COMPLEXITY.1).collect();
        if scene_row(config, row) {
            let a = &mut c.aquarium;
            let range = |(lo, hi): (u8, u8)| (lo..=hi).collect::<Vec<u8>>();
            match row {
                1 => a.motion = aquarium::MOTIONS[cycle(aquarium::MOTIONS.iter().position(|m| m.1 == a.motion).unwrap_or(0), aquarium::MOTIONS.len())].1,
                2 if follow_row(config, row) => a.follow = next_follow(a.follow, &self.fish.1, step),
                2 => a.speed = next(&range(aquarium::SPEED), a.speed, step),
                3 => a.density = next(&range(aquarium::DENSITY), a.density, step),
                4 => a.brightness = next(&(aquarium::BRIGHTNESS.0..=aquarium::BRIGHTNESS.1).step_by(10).collect::<Vec<u8>>(), a.brightness, step),
                5 => a.paused = !a.paused,
                WATER_ROW => a.water = !a.water,
                SAND_ROW => a.sand = !a.sand,
                PALETTE_ROW => a.palette = aquarium::Palette::ALL[cycle(aquarium::Palette::ALL.iter().position(|&p| p == a.palette).unwrap_or(0), aquarium::Palette::ALL.len())],
                MIND_ROW => a.intelligence = !a.intelligence,
                BRAIN_ROW => {
                    let backends = aquarium::brain::BACKENDS;
                    a.brain = backends[cycle(backends.iter().position(|b| b.1 == a.brain).unwrap_or(0), backends.len())].1;
                }
                RATE_ROW => a.brain_rate = next(&range(aquarium::brain::RATES), a.brain_rate, step),
                BUDGET_ROW => a.brain_budget = next(&BUDGETS, a.brain_budget, step),
                WORK_ROW => a.fish_cap = next(&CAPS, a.fish_cap, step),
                BEAMS_ROW => a.beams = next(&(aquarium::BEAMS.0..=aquarium::BEAMS.1).step_by(10).collect::<Vec<u8>>(), a.beams, step),
                LENS_ROW => a.lens = a.lens.other(),
                DETAIL_ROW => a.detail = aquarium::Detail::ALL[cycle(aquarium::Detail::ALL.iter().position(|&d| d == a.detail).unwrap_or(1), aquarium::Detail::ALL.len())],
                STEER_ROW => a.steer = aquarium::Steering::ALL[cycle(aquarium::Steering::ALL.iter().position(|&s| s == a.steer).unwrap_or(0), aquarium::Steering::ALL.len())],
                SWIM_ROW => a.always_swim = !a.always_swim,
                HORIZON_ROW => a.horizon = aquarium::Horizon::ALL[cycle(aquarium::Horizon::ALL.iter().position(|&h| h == a.horizon).unwrap_or(0), aquarium::Horizon::ALL.len())],
                _ => a.fps = next(&range(aquarium::FPS), a.fps, step),
            }
            return (c != *config).then_some(c);
        }
        match row {
            0 => {
                let file = if file.is_empty() { String::from("data/background.bmp") } else { file };
                let kinds = [Picture::None, Picture::Abstract, Picture::Image(file.clone()), Picture::Combined(file), Picture::Aquarium];
                let at = match c.picture { Picture::None => 0, Picture::Abstract => 1, Picture::Image(_) => 2, Picture::Combined(_) => 3, Picture::Aquarium => 4 };
                c.picture = kinds[cycle(at, kinds.len())].clone();
            }
            FILE => { if file.is_empty() { return None; } c.picture = c.picture.with_file(file); }
            2 => c.pattern = PATTERNS[cycle(PATTERNS.iter().position(|p| p.1 == c.pattern).unwrap_or(0), PATTERNS.len())].1,
            3 => c.speed = next(&SPEEDS, c.speed, step),
            4 => c.contrast = next(&fives, c.contrast, step),
            5 => c.complexity = next(&complexities, c.complexity, step),
            6 => c.info = next(&fives, c.info, step),
            7 => c.time = !c.time,
            8 => c.seconds = !c.seconds,
            9 => c.time_size = next(&TIME_SIZES, c.time_size, step),
            10 => c.date = !c.date,
            11 => c.cpu = !c.cpu,
            12 => c.memory = !c.memory,
            13 => c.battery = !c.battery,
            14 => c.net = !c.net,
            15 => c.text_size = next(&TEXT_SIZES, c.text_size, step),
            16 => c.place = PLACES[cycle(PLACES.iter().position(|p| *p == c.place).unwrap_or(4), PLACES.len())],
            17 => c.face = FACES[cycle(FACES.iter().position(|f| f.1 == c.face).unwrap_or(0), FACES.len())].1,
            FRAMES_ROW => c.frame_ms = next(&FRAMES, c.frame_ms, step),
            _ => return None,
        }
        (c != *config).then_some(c)
    }

    /// A key: arrows move (Tab between the pages and the page), Left/Right step the row's value, Space or Enter
    /// change it on (and tick a box), typing edits the image's file on its row (Enter takes it), Esc or Alt+S closes.
    pub fn key(&mut self, key: Key, config: &Config) -> Outcome {
        // The keys bring the chosen row back into sight (100005-APP-0211).
        self.scroll = None;
        if self.browser.is_some() { return self.browse_key(key, config); }
        if key.code() == Code::Esc || (key.alt() && key.letter() == Some('s')) { return Outcome::Close; }
        let enterable = enterable(self.page);
        if key.code() == Code::Tab { self.on_pages = !self.on_pages || !enterable; return Outcome::Stay; }
        if self.on_pages {
            match key.code() {
                Code::Up => self.open(self.page.saturating_sub(1), config),
                Code::Down => self.open((self.page + 1).min(PAGES.len() - 1), config),
                Code::Right | Code::Enter if enterable => self.on_pages = false,
                Code::Right | Code::Enter => self.to_read(),
                _ => {}
            }
            return Outcome::Stay;
        }
        if self.page == DATE { return self.clock_key(key); }
        if self.page == KEYBOARD {
            let step = match key.code() {
                Code::Up => { (self.key_row, self.message) = (0, None); return Outcome::Stay }
                Code::Down => { (self.key_row, self.message) = (KEYBOARD_ROWS.len() - 1, None); return Outcome::Stay }
                Code::Left => -1,
                Code::Right | Code::Enter => 1,
                Code::Char if key.char() == Some(' ') => 1,
                _ => return Outcome::Stay,
            };
            return self.keymap_step(self.key_row, step);
        }
        if self.page == NETWORK && self.net_row == NAME_ROW {
            // The machine's name: typed, Enter sets it through the shell; ↑ back to the rows above.
            match key.code() {
                Code::Up => self.net_row -= 1,
                Code::Down | Code::Tab => {}
                _ => if let Edit::Submit = self.hostname.key(key) {
                    let name = String::from(self.hostname.as_str().trim());
                    if name.is_empty() { self.message = Some(String::from("Type the machine's name, then Enter")); } else { return Outcome::SetHostname(name); }
                },
            }
            return Outcome::Stay;
        }
        if self.page == NETWORK {
            match key.code() {
                Code::Up => self.net_row = self.net_row.saturating_sub(1),
                Code::Down => self.net_row = (self.net_row + 1).min(NAME_ROW),
                Code::Left => self.on_pages = true,
                Code::Right | Code::Enter => return self.network(),
                Code::Char if key.char() == Some(' ') => return self.network(),
                _ => {}
            }
            return Outcome::Stay;
        }
        if self.page == SOUND {
            let step = match key.code() {
                Code::Up => { (self.sound_row, self.message) = (self.sound_row.saturating_sub(1), None); return Outcome::Stay }
                Code::Down => { (self.sound_row, self.message) = ((self.sound_row + 1).min(SOUND_ROWS.len() - 1), None); return Outcome::Stay }
                Code::Left => -1,
                Code::Right | Code::Enter => 1,
                Code::Char if key.char() == Some(' ') => 1,
                _ => return Outcome::Stay,
            };
            return self.sound_step(self.sound_row, step);
        }
        if self.page == SCREEN {
            let step = match key.code() {
                Code::Up => { (self.screen_row, self.message) = (self.screen_row.saturating_sub(1), None); return Outcome::Stay }
                Code::Down => { (self.screen_row, self.message) = ((self.screen_row + 1).min(self.screen_count() - 1), None); return Outcome::Stay }
                Code::Left => -1,
                Code::Right | Code::Enter => 1,
                Code::Char if key.char() == Some(' ') => 1,
                _ => return Outcome::Stay,
            };
            return self.screen_step(config, self.screen_row, step);
        }
        // The page's rows as the picture has them now: a row another picture took away gives way to the first.
        let rows = page_rows(config, self.page);
        if rows.is_empty() { return Outcome::Stay; }
        let at = place_of_row(config, self.page, self.row);
        self.row = rows[at];
        match key.code() {
            Code::Up => { (self.row, self.message) = (rows[at.saturating_sub(1)], None); Outcome::Stay }
            Code::Down => { (self.row, self.message) = (rows[(at + 1).min(rows.len() - 1)], None); Outcome::Stay }
            Code::F(3) if self.row == FILE && !scene_row(config, FILE) => { self.browse(); Outcome::Stay }
            _ if self.row == FILE && !scene_row(config, FILE) => match self.file.key(key) {
                Edit::Submit if self.file.as_str().trim().is_empty() => { self.browse(); Outcome::Stay }
                Edit::Submit => self.take_file(config),
                _ => Outcome::Stay,
            },
            Code::Left if STEPPED.contains(&self.row) || scene_row(config, self.row) || self.row == ICON_ROW => self.changed(config, self.row, -1),
            Code::Left => { self.on_pages = true; Outcome::Stay }
            Code::Right => self.changed(config, self.row, 1),
            Code::Enter => self.changed(config, self.row, 0),
            Code::Char if key.char() == Some(' ') => self.changed(config, self.row, 0),
            _ => Outcome::Stay,
        }
    }

    // Enter on the file's row: the file typed becomes the picture; when it is the picture already, the choice of
    // another opens in its directory, the file chosen there (the maintainer, 2026-10-30: no name to erase first).
    fn take_file(&mut self, config: &Config) -> Outcome {
        match self.change(config, FILE, 0) {
            Some(c) => { self.message = None; Outcome::Changed(c) }
            None => { let why = self.why(config, FILE, 0); self.offer(why); Outcome::Stay }
        }
    }

    /// A picture wm could not show: when it came from the file's row or the browser, the choice of another, saying
    /// why; a kind stepped on the Picture row keeps the notice alone, so the arrows go on stepping.
    pub fn not_shown(&mut self, why: String) {
        if self.page == PICTURE && self.row == FILE && !self.on_pages { self.offer(why); }
    }

    /// The choice of a picture instead of the file typed, saying why: it is the picture already, or wm could not show
    /// it (000-APP-0072).
    pub fn offer(&mut self, why: String) {
        self.browse();
        if let Some(b) = self.browser.as_mut() { b.why = Some(why); }
    }

    // Browsing for the picture (000-APP-0072): from the directory of the file named, else data/.
    fn browse(&mut self) {
        let named = self.file.as_str().trim();
        let dir = match named.rfind('/') { Some(i) => String::from(&named[..i]), None => match named.find(':') { Some(i) => String::from(&named[..=i]), None => String::from(if named.is_empty() { "data" } else { "" }) } };
        let mut browser = Browser::open(&dir, self.lister);
        if browser.problem.is_some() && !dir.is_empty() { browser = Browser::open("", self.lister); }
        if let Some(at) = browser.entries.iter().position(|e| !e.1 && self.file.as_str().trim().ends_with(e.0.as_str())) { browser.selected = at; }
        (self.browser, self.message) = (Some(browser), None);
    }

    // A key while browsing: ↑↓ PgUp PgDn Home End choose, Enter opens a directory or takes a picture, Backspace goes up,
    // Esc goes back to the rows.
    fn browse_key(&mut self, key: Key, config: &Config) -> Outcome {
        let Some(b) = self.browser.as_mut() else { return Outcome::Stay };
        let last = b.entries.len().saturating_sub(1);
        match key.code() {
            Code::Esc => { self.browser = None; return Outcome::Stay }
            Code::Up => b.selected = b.selected.saturating_sub(1),
            Code::Down => b.selected = (b.selected + 1).min(last),
            Code::PageUp => b.selected = b.selected.saturating_sub(10),
            Code::PageDown => b.selected = (b.selected + 10).min(last),
            Code::Home => b.selected = 0,
            Code::End => b.selected = last,
            Code::Backspace => { let up = b.up(); self.browser = Some(Browser::open(&up, self.lister)); }
            Code::Enter => return self.browse_enter(config),
            _ => {}
        }
        Outcome::Stay
    }

    // Enter on the entry chosen: a directory is opened (`..` the one above), a picture becomes the background.
    fn browse_enter(&mut self, config: &Config) -> Outcome {
        let Some(b) = self.browser.as_ref() else { return Outcome::Stay };
        let Some((name, dir)) = b.entries.get(b.selected).cloned() else { return Outcome::Stay };
        if dir {
            let (from, to) = (b.dir.clone(), if name == ".." { b.up() } else { b.path(&name) });
            let mut next = Browser::open(&to, self.lister);
            // Back up: the cursor on the directory left.
            if name == ".." { if let Some(at) = next.entries.iter().position(|e| e.1 && next.path(&e.0) == from) { next.selected = at; } }
            self.browser = Some(next);
            return Outcome::Stay;
        }
        let path = b.path(&name);
        self.browser = None;
        self.file = InputLine::new();
        for ch in path.chars() { self.file.insert(ch); }
        self.row = FILE;
        let config = Config { picture: config.picture.with_file(String::new()), ..config.clone() };
        self.changed(&config, FILE, 0)
    }

    // The keyboard page's row `row` stepped by `step` (round): set at once through the shell, which answers what it set.
    fn keymap_step(&mut self, row: usize, step: i32) -> Outcome {
        let Some((layout, switch)) = self.keymap else {
            self.message = Some(String::from(if self.shell { "The keyboard cannot be read through the shell" } else { "Setting the keyboard needs the shell's commands, which wm does not hold" }));
            return Outcome::Stay;
        };
        let round = |now: usize, n: usize| (now as i32 + step).rem_euclid(n as i32) as usize;
        let (layout, switch) = if row == 0 { (round(layout, LAYOUTS.len()), switch) } else { (layout, round(switch, SWITCHES.len())) };
        Outcome::SetKeymap { layout, switch }
    }

    /// The keyboard page's lines as shown: each row's name and value.
    pub fn keymap_rows(&self) -> Vec<(&'static str, String)> {
        let value = |names: &[&str], i: Option<usize>| i.and_then(|i| names.get(i)).map_or(String::from("< ? >"), |n| format!("< {} >", n));
        Vec::from([(KEYBOARD_ROWS[0], value(&LAYOUTS, self.keymap.map(|k| k.0))), (KEYBOARD_ROWS[1], value(&SWITCHES, self.keymap.map(|k| k.1)))])
    }

    // The network page's row: what it starts, Settings closed so its window is in front.
    fn network(&mut self) -> Outcome {
        let (name, command, _) = NETWORK_ROWS[self.net_row];
        self.message = Some(format!("{}: {}", name, command));
        Outcome::Run(String::from(command))
    }

    // Page `page` shown, its line about the last try gone; another of the background's pages from its first row.
    fn open(&mut self, page: usize, config: &Config) {
        if page != self.page {
            (self.message, self.scroll) = (None, None);
            if let Some(&first) = page_rows(config, page).first() { self.row = first; }
        }
        self.page = page;
    }

    // Enter or a click on a page that is only to read: it says so.
    // Row `row` of the sound page stepped (a slider by SOUND_STEP, a box ticked over): the shell's line that sets it.
    fn sound_step(&mut self, row: usize, step: i32) -> Outcome {
        if !self.shell { self.message = Some(String::from("Setting the levels needs the shell's commands, which wm does not hold")); return Outcome::Stay; }
        let Some(sound) = &self.sound else { self.message = Some(String::from("The levels cannot be read through the shell")); return Outcome::Stay };
        let slide = |now: u8| if step < 0 { now.saturating_sub(SOUND_STEP) } else { now.saturating_add(SOUND_STEP).min(100) };
        let line = match row {
            0 => format!("volume {}", slide(sound.volume)),
            1 => String::from(if sound.muted { "volume unmute" } else { "volume mute" }),
            2 => format!("mic {}", slide(sound.gain)),
            _ => match sound.boost {
                Some(on) => String::from(if on { "mic boost off" } else { "mic boost on" }),
                None => { self.message = Some(String::from("This microphone has no boost")); return Outcome::Stay; }
            },
        };
        self.message = None;
        Outcome::Level(line)
    }

    /// The sound page's rows: each with its value.
    pub fn sound_rows(&self) -> Vec<(&'static str, String)> {
        let Some(s) = &self.sound else { return SOUND_ROWS.iter().map(|&r| (r, String::from("?"))).collect() };
        let tick = |on: bool| String::from(if on { "[x]" } else { "[ ]" });
        Vec::from([(SOUND_ROWS[0], format!("< {:>3} % >", s.volume)), (SOUND_ROWS[1], tick(s.muted)), (SOUND_ROWS[2], format!("< {:>3} % >", s.gain)),
                   (SOUND_ROWS[3], s.boost.map_or(String::from("none on this device"), tick))])
    }

    fn to_read(&mut self) {
        self.message = Some(format!("{}: a page to read; nothing is set here yet", PAGES[self.page]));
    }

    // Row `row` changed by `step`, or a line saying why it stays.
    fn changed(&mut self, config: &Config, row: usize, step: i32) -> Outcome {
        match self.change(config, row, step) {
            Some(c) => { self.message = None; Outcome::Changed(c) }
            None => { self.message = Some(self.why(config, row, step)); Outcome::Stay }
        }
    }

    // Why row `row` did not change.
    fn why(&self, config: &Config, row: usize, step: i32) -> String {
        if row == ICON_ROW { return format!("Icon fade is already {}%", config.icon_transparency); }
        if follow_row(config, row) { return String::from("No fish here to follow yet: auto takes the nearest that comes"); }
        if scene_row(config, row) {
            let a = &config.aquarium;
            let value = match row {
                2 => format!("{}", a.speed),
                3 => format!("{}", a.density),
                4 => format!("{}%", a.brightness),
                FRAMES_ROW => format!("{} a second", a.fps),
                RATE_ROW => format!("{} a second", a.brain_rate),
                BUDGET_ROW => format!("{} us a step", a.brain_budget),
                WORK_ROW => a.fish_cap.map_or(String::from("auto"), |n| format!("{} fish", n)),
                BEAMS_ROW => format!("{} of 100", a.beams),
                _ => String::new(),
            };
            return format!("{} is at its {} already: {}", row_name(config, row), if step < 0 { "lowest" } else { "highest" }, value);
        }
        let file = self.file.as_str().trim();
        let value = match row {
            3 => format!("{}", config.speed),
            4 => format!("{}%", config.contrast),
            5 => format!("{}", config.complexity),
            6 => format!("{}%", config.info),
            9 => format!("{}%", config.time_size),
            15 => format!("{}%", config.text_size),
            FRAMES_ROW => frames(config),
            _ => String::new(),
        };
        match row {
            FILE if file.is_empty() => String::from("Type the image's file here (BMP, PNG, GIF, WebP or JPEG), then Enter; F3 or Enter: browse"),
            FILE => format!("{} is the picture already: choose another, or Esc", file),
            3..=6 | 9 | 15 | FRAMES_ROW => format!("{} is at its {} already: {}", ROWS[row], if step < 0 { "lowest" } else { "highest" }, value),
            _ => format!("{} stays as it is", ROWS[row]),
        }
    }

    /// The window's frame on a screen of the given cells.
    pub fn area(&self) -> Rect { self.layout().window }

    /// Where its parts are on this screen (100005-APP-0204).
    pub fn layout(&self) -> Layout { layout(self.screen) }

    /// A click at cell (x, y): a page's name opens it, a row is chosen and its value changed (on its `<` or `>`: one
    /// down or up, 100005-APP-0208), a click on a page to read says so, a click outside the window closes it.
    pub fn click(&mut self, x: usize, y: usize, config: &Config) -> Outcome { self.hit(x, y, None, config) }

    /// The button or the finger down at cell (x, y): what it does waits for it to come up (100005-APP-0208).
    pub fn press(&mut self, x: usize, y: usize) { self.press = Some((x, y)); }

    /// The button or the finger up at cell (x, y) (100005-APP-0208): moved along a row by SWIPE cells or more, more
    /// across than up or down, it steps the value of the row where it went down, down to the left and up to the right;
    /// moved less, a click where it went down; moved two rows or more, more up or down than across, from one of the
    /// background page's rows, it scrolls them as far, the rows following the finger (100005-APP-0211); otherwise nothing.
    pub fn release(&mut self, x: usize, y: usize, config: &Config) -> Outcome {
        let Some((px, py)) = self.press.take() else { return Outcome::Stay };
        let (dx, dy) = (x as i64 - px as i64, y as i64 - py as i64);
        if dx.abs() >= SWIPE as i64 && dx.abs() > 2 * dy.abs() { return self.hit(px, py, Some(if dx < 0 { -1 } else { 1 }), config); }
        if dx.abs() < SWIPE as i64 && dy.abs() <= 1 { return self.click(px, py, config); }
        if dy.abs() >= 2 && dy.abs() > dx.abs() { self.scroll_rows(px, py, -dy, config); }
        Outcome::Stay
    }

    /// The background page's first row shown in a page of `shown` rows: where a finger scrolled it, or down to the
    /// chosen row.
    pub fn first_shown(&self, config: &Config, shown: usize) -> usize {
        match self.scroll {
            Some(first) => first.min(row_count(config, self.page).saturating_sub(shown.max(1))),
            None => first_row_in(config, self.page, self.row, shown),
        }
    }

    // A finger's vertical swipe that began at cell (x, y): begun on one of the background page's rows (not its title),
    // `by` rows further down (up when negative), from the first to the last; nothing chosen or changed.
    fn scroll_rows(&mut self, x: usize, y: usize, by: i64, config: &Config) {
        let (page, shown) = (self.layout().page, self.layout().rows_shown());
        if !background_page(self.page) || self.browser.is_some() || !page.contains(x, y) || !(1..=shown).contains(&(y - page.y)) { return; }
        let most = row_count(config, self.page).saturating_sub(shown.max(1)) as i64;
        self.scroll = Some((self.first_shown(config, shown) as i64 + by).clamp(0, most) as usize);
    }

    // A click at cell (x, y), or a swipe `swipe` (-1 left, 1 right) that began there: a swipe only steps a row's value.
    fn hit(&mut self, x: usize, y: usize, swipe: Option<i32>, config: &Config) -> Outcome {
        let layout = self.layout();
        let (inner, page) = (layout.window.inner(), layout.page);
        if layout.dismiss().contains(x, y) {
            if swipe.is_some() || self.browser.take().is_some() { return Outcome::Stay; }
            return Outcome::Close;
        }
        if let Some(b) = self.browser.as_mut() {
            // A click on an entry chooses it and does what Enter does; elsewhere in the window nothing, outside it Esc.
            if swipe.is_some() { return Outcome::Stay; }
            if !inner.contains(x, y) { self.browser = None; return Outcome::Stay; }
            let room = page.h.saturating_sub(3);
            let first = b.selected.saturating_sub(room.saturating_sub(1));
            if page.contains(x, y) && y > page.y && first + y - page.y - 1 < b.entries.len() && y - page.y - 1 < room {
                b.selected = first + y - page.y - 1;
                return self.browse_enter(config);
            }
            return Outcome::Stay;
        }
        if !inner.contains(x, y) { return if swipe.is_some() { Outcome::Stay } else { Outcome::Close }; }
        if let Some(i) = layout.page_of(x, y) {
            if swipe.is_none() { self.open(i, config); self.on_pages = true; }
            return Outcome::Stay;
        }
        if !page.contains(x, y) { return Outcome::Stay; }
        let cy = y - page.y;
        // The cell within a row's value, which starts after its name's 11 cells and a space, for its arrows.
        let at = x as i64 - (page.x + 12) as i64;
        let (shown, first) = (layout.rows_shown(), self.first_shown(config, layout.rows_shown()));
        let lines = page_rows(config, self.page);
        if background_page(self.page) && (1..=shown).contains(&cy) && first + cy - 1 < lines.len() {
            (self.row, self.on_pages, self.message) = (lines[first + cy - 1], false, None);
            let step = swipe.or_else(|| self.rows(config).get(self.row).and_then(|(_, value)| arrow(value, at))).unwrap_or(0);
            if self.row != FILE || scene_row(config, FILE) { return self.changed(config, self.row, step); }
            if swipe.is_some() { return Outcome::Stay; }
            if self.file.as_str().trim().is_empty() { self.browse(); return Outcome::Stay; }
            // The picture's own file clicked: the choice of another (a file typed but not taken waits for Enter).
            if self.change(config, FILE, 0).is_none() { return self.take_file(config); }
        }
        // A page to read says so.
        if !enterable(self.page) {
            if swipe.is_none() { self.to_read(); }
            return Outcome::Stay;
        }
        // The sound page: a click on a row chooses it and steps it on.
        if self.page == SOUND && (1..=SOUND_ROWS.len()).contains(&cy) {
            (self.sound_row, self.on_pages) = (cy - 1, false);
            let step = swipe.or_else(|| arrow(&self.sound_rows()[self.sound_row].1, at)).unwrap_or(1);
            return self.sound_step(self.sound_row, step);
        }
        // The keyboard page: a click on a row chooses it and steps it on.
        if self.page == KEYBOARD && (1..=KEYBOARD_ROWS.len()).contains(&cy) {
            (self.key_row, self.on_pages) = (cy - 1, false);
            let step = swipe.or_else(|| arrow(&self.keymap_rows()[self.key_row].1, at)).unwrap_or(1);
            return self.keymap_step(self.key_row, step);
        }
        // The network page: a click on a row starts what it opens.
        if swipe.is_some() && self.page == NETWORK { return Outcome::Stay; }
        if self.page == NETWORK && (1..=NETWORK_ROWS.len()).contains(&cy) {
            (self.net_row, self.on_pages) = (cy - 1, false);
            return self.network();
        }
        if self.page == NETWORK && cy == NAME_ROW + 1 {
            (self.net_row, self.on_pages) = (NAME_ROW, false);
            return Outcome::Stay;
        }
        // The screen page: a click on a row chooses it and steps it on.
        if self.page == SCREEN && (1..=self.screen_count()).contains(&cy) {
            (self.screen_row, self.on_pages) = (cy - 1, false);
            let step = swipe.or_else(|| self.screen_rows(config).get(self.screen_row).and_then(|(_, value)| arrow(value, at))).unwrap_or(1);
            return self.screen_step(config, self.screen_row, step);
        }
        // The date page: a field is chosen (← →, its arrows or a swipe change it), the button sets the clock.
        if self.page == DATE && (1..=CLOCK_ROWS.len()).contains(&cy) {
            (self.clock_row, self.on_pages, self.typed) = (cy - 1, false, None);
            if self.clock_row == SET { return if swipe.is_some() { Outcome::Stay } else { self.set() }; }
            if let Some(step) = swipe.or_else(|| arrow(&self.clock_value(self.clock_row), at)) { return self.clock_step(step); }
        }
        Outcome::Stay
    }

    /// The background page's lines as shown: each row's name and value.
    pub fn rows(&self, config: &Config) -> Vec<(&'static str, String)> {
        let check = |on: bool| String::from(if on { "[x]" } else { "[ ]" });
        let picture = match config.picture { Picture::None => "none (the ░ desktop)", Picture::Abstract => "abstract (a moving pattern)", Picture::Image(_) => "image (BMP, PNG, GIF, WebP or JPEG)",
                                             Picture::Combined(_) => "combined (the image, lit by the pattern)", Picture::Aquarium => "aquarium (fish on a reef, in letters)" };
        let picture = if picture.chars().count() + 16 > self.layout().page.w { picture.split(" (").next().unwrap_or(picture) } else { picture };
        let pattern = PATTERNS.iter().find(|p| p.1 == config.pattern).map_or("waves", |p| p.0);
        let place = match config.place { Place::TopLeft => "top left", Place::TopRight => "top right", Place::Center => "centre", Place::BottomLeft => "bottom left", Place::BottomRight => "bottom right" };
        let browse = if self.layout().stacked { "Tap to browse" } else { "(type it, or Enter or F3: browse)" };
        let mut rows = Vec::from([(ROWS[0], format!("< {} >", picture)), (ROWS[1], if self.file.as_str().is_empty() { String::from(browse) } else { String::from(self.file.as_str()) }), (ROWS[2], format!("< {} >", pattern)),
                   (ROWS[3], format!("< {} >  1 slow (for work) to 50 fast (for a show)", config.speed)), (ROWS[4], format!("< {}% >{}", config.contrast, if matches!(config.picture, Picture::Combined(_)) { "  the image's brightness, up and down" } else { "" })),
                   (ROWS[5], format!("< {} >  1 to 5: more waves, rings, curtains, blobs", config.complexity)),
                   (ROWS[6], format!("< {}% >  of what is shown over the picture", config.info)),
                   (ROWS[7], check(config.time)), (ROWS[8], format!("{} of the time", check(config.seconds))),
                   (ROWS[9], format!("< {}% >  the time's digits", config.time_size)), (ROWS[10], check(config.date)), (ROWS[11], check(config.cpu)),
                   (ROWS[12], check(config.memory)), (ROWS[13], format!("{}  its charge, and the time left or to full", check(config.battery))),
                   (ROWS[14], format!("{}  every card's frames a second, in and out", check(config.net))),
                   (ROWS[15], format!("< {}% >  the lines under the time", config.text_size)), (ROWS[16], format!("< {} >", place)),
                   (ROWS[17], String::from(if config.face == Face::Analog { "< analog >  a dial, and gauges of CPU, memory, battery" } else { "< digital >  digits, and a graph of the CPU" })),
                   (ROWS[FRAMES_ROW], format!("< {} >  fewer frames, less tearing", frames(config)))]);
        let fade = (ICON_LABEL, format!("< {}% >  desktop icon transparency", config.icon_transparency));
        rows.push(fade);
        if config.picture != Picture::Aquarium { return rows; }
        // The aquarium's rows in place of the image's and the pattern's (000-APP-0171).
        let a = &config.aquarium;
        let seed = a.seed.map_or_else(|| String::from("a new reef at each start"), |s| format!("reef {} (data/wm.conf)", s));
        let motion = match a.motion {
            aquarium::Motion::Aquarium => String::from("< aquarium >  the camera stays at the anemone"),
            aquarium::Motion::Travel if a.always_swim && a.steer != aquarium::Steering::Off && self.tilt => String::from("< travel >  pass anemones without stopping"),
            aquarium::Motion::Travel => String::from("< travel >  the camera swims on, stopping at each anemone"),
            aquarium::Motion::FishEye => String::from("< fish-eye >  through a fish's eyes"),
            aquarium::Motion::Showcase => format!("< showcase >  anemone {} s, travel {} s, a fish {} s", a.show.anemone, a.show.travel, a.show.fish),
        };
        let (followed, here) = (self.fish.0, self.fish.1.len());
        let camera = match (a.motion, a.follow) {
            (aquarium::Motion::FishEye, aquarium::Follow::Auto) => format!("< auto >  the nearest fish{}", followed.map_or(String::new(), |t| format!(": fish {} of {}", t, here))),
            (aquarium::Motion::FishEye, aquarium::Follow::Number(n)) if followed == Some(n) => format!("< fish {} >  of {} fish here", n, here),
            (aquarium::Motion::FishEye, aquarium::Follow::Number(n)) => format!("< fish {} >  not here: {}", n, followed.map_or(String::from("none followed"), |t| format!("fish {} instead", t))),
            _ => format!("< {} >  0 holds the camera, 5 the reef's pace, 10 fast", a.speed),
        };
        let scene = [motion, camera, format!("< {} >  1 few to 5 many", a.density),
                     format!("< {}% >", a.brightness), format!("< {} >  {}", if a.paused { "paused" } else { "on" }, seed)];
        for (i, value) in scene.into_iter().enumerate() { rows[i + 1] = (row_name(config, i + 1), value); }
        rows[FRAMES_ROW] = ("Frames", format!("< {} a second >  5 to 20", a.fps));
        // The water's and the sand's colours (000-APP-0175), and the fish's intelligence, apart from the camera's
        // motion (000-APP-0174).
        let name = a.brain.name();
        rows.extend([(COLOUR_ROWS[0], format!("{}  {}", check(a.water), if a.water { "the water's blues" } else { "black water" })),
                     (COLOUR_ROWS[1], format!("{}  {}", check(a.sand), if a.sand { "the sea floor's sand colour" } else { "the water's colour over the sea floor" })),
                     (COLOUR_ROWS[2], format!("< {} >  {}", a.palette.name(), match a.palette { aquarium::Palette::Bright => "deeper water between the beams", aquarium::Palette::Soft => "brighter light over all the water" })),
                     (MIND_ROWS[0], String::from(if a.intelligence { "< on >  a model steers the fish, at its cost" } else { "< off >  the fish steer by their rules" })),
                     (MIND_ROWS[1], if a.brain.available() { format!("< {} >", name) } else { format!("< {} >  refused: MIND Core has no {} backend yet", name, name.to_uppercase()) }),
                     (MIND_ROWS[2], format!("< {} a second >  for each fish, 1 to 10", a.brain_rate)),
                     (MIND_ROWS[3], format!("< {} us a step >  250 to 5000", a.brain_budget))]);
        // The workload (000-APP-0180): the cap told apart from the fish here now.
        let detail = match a.detail { aquarium::Detail::Low => "fewer points on each fish: cheaper", aquarium::Detail::Normal => "a point for each cell a fish covers",
                                      aquarium::Detail::High => "more points on each fish: dearer" };
        rows.extend([(WORK_ROWS[0], match a.fish_cap { None => format!("< auto >  as many as Fish brings; {} here now", here), Some(n) => format!("< {} >  {} here now", n, here) }),
                     (WORK_ROWS[1], format!("< {} of 100 >  of the light's beams, each with its pool on the sand", a.beams)),
                     (WORK_ROWS[2], format!("< {} >  {}", a.detail.name(), detail))]);
        // The tilt (100005-APP-0206): what it steers from, and whether a sensor spoke.
        let steer = match a.steer {
            aquarium::Steering::Off => String::from("the fish and the camera swim by themselves"),
            s => format!("the phone held 45 degrees {}: a fish in fish-eye, the camera in travel{}", if s == aquarium::Steering::Forward { "forward, sitting" } else { "back, lying" },
                         if self.tilt { "" } else { "; no tilt sensor here" }),
        };
        rows.push((STEER_ROWS[0], format!("< {} >  {}", a.steer.name(), steer)));
        rows.push((STEER_ROWS[1], format!("{}  keep moving with tilt steering", check(a.always_swim))));
        // The horizon (100005-APP-0214): along the screen, or level with the ground by the same sensor.
        let horizon = match a.horizon {
            aquarium::Horizon::Screen => String::from("along the screen"),
            aquarium::Horizon::Level => format!("level with the ground as the phone turns{}", if self.tilt { "" } else { "; no tilt sensor here" }),
        };
        rows.push((STEER_ROWS[2], format!("< {} >  {}", a.horizon.name(), horizon)));
        if a.motion.turns() { rows.push(("Eye lens", format!("< {} >  while looking through a fish’s eyes", a.lens.name()))); }
        rows
    }

    /// Draws the window; returns where the text cursor is (on the image file's row while it is chosen).
    pub fn draw(&self, grid: &mut Grid, theme: &Theme, config: &Config) -> Option<(usize, usize)> {
        let layout = self.layout();
        grid.frame_titled(layout.window, crate::tui::Line::Double, "Settings", theme.dialog_frame, theme.dialog_frame);
        let inner = layout.window.inner();
        grid.fill(inner, ' ', theme.dialog);
        grid.fill(layout.pages, ' ', theme.panel);
        // Beside the page, the background's pages under their heading (100005-APP-0214).
        if let Some((hx, hy, hw)) = layout.heading_at() { grid.text_padded(hx, hy, &format!(" {}", GROUP), hw, theme.header); }
        for (i, name) in PAGES.iter().enumerate() {
            let style = if i != self.page { theme.panel } else if self.on_pages { theme.selected } else { theme.menu_selected };
            let (px, py, pw) = layout.page_at(i);
            let indent = if !layout.stacked && background_page(i) { "   " } else { " " };
            grid.text_padded(px, py, &format!("{}{}", indent, name), pw, style);
        }
        if layout.stacked { for x in inner.x..inner.right() { grid.put(x, layout.pages.bottom(), '─', theme.dialog); } }
        else { for y in inner.y..inner.bottom() { grid.put(inner.x + LIST - 1, y, '│', theme.dialog); } }
        let (x, w, top, page) = (layout.page.x, layout.page.w, layout.page.y, layout.page);
        let clip = Clip { bottom: page.bottom() };
        // Keep the active row solid and distinguish each value from its label and explanation.
        let field = |grid: &mut Grid, y: usize, line: &str, chosen: bool| {
            if y >= page.bottom() { return; }
            let value = line.get(12..).unwrap_or("");
            let end = if value.starts_with("< ") { value.find('>') } else if value.starts_with('[') { value.find(']') } else { None };
            let compact = layout.stacked && line.chars().count() > w;
            let text = if compact { end.map_or(line, |at| &line[..13 + at]) } else { line };
            grid.text_padded(x, y, text, w, if chosen { theme.selected } else { theme.dialog });
            if !chosen {
                if let Some(last) = end {
                    let cells = value[..=last].chars().count().min(w.saturating_sub(12));
                    grid.restyle(Rect::new(x + 12, y, cells, 1), theme.accent);
                }
            }
        };
        let mut cursor = None;
        if let (PICTURE, Some(b)) = (self.page, &self.browser) {
            // The picture's file (000-APP-0072): the directory, its directories and pictures, the one chosen.
            let shown = if b.dir.is_empty() { String::from("/") } else { b.dir.clone() };
            let title = if layout.stacked { "Picture" } else { "Choose the picture (BMP, PNG, GIF, WebP, JPEG)" };
            grid.text_max(x, top, &format!("{}: {}", title, shown), w, theme.dialog);
            let room = page.h.saturating_sub(3);
            let first = b.selected.saturating_sub(room.saturating_sub(1));
            for (i, (name, dir)) in b.entries.iter().enumerate().skip(first).take(room) {
                let line = if *dir && !name.ends_with(':') { format!(" {}/", name) } else { format!(" {}", name) };
                grid.text_padded(x, top + 1 + i - first, &line, w, if i == b.selected { theme.selected } else if *dir { theme.accent } else { theme.dialog });
            }
            let note = match (&b.problem, b.entries.iter().any(|e| !e.1)) {
                (Some(why), _) => format!("{} cannot be read: {}", shown, why),
                (None, false) => String::from("No picture here: a directory, or Backspace to go up"),
                (None, true) => format!("{} pictures here", b.entries.iter().filter(|e| !e.1).count()),
            };
            if let Some(why) = &b.why { grid.text_max(x, page.bottom().saturating_sub(2), why, w, theme.accent); }
            grid.text_max(x, page.bottom().saturating_sub(1), &note, w, theme.accent);
        } else if background_page(self.page) {
            // The page's rows that fit, scrolled down to the chosen one; the title says which way more are.
            let shown = layout.rows_shown();
            let (rows, ids, first) = (self.rows(config), page_rows(config, self.page), self.first_shown(config, shown));
            let more = match (first > 0, ids.len() > first + shown) { (true, true) => "  ↑↓ more rows", (true, false) => "  ↑ more rows", (false, true) => "  ↓ more rows", _ => "" };
            // Under the pages' list (a phone) the list says which page it is; the title leaves room for the arrows.
            let title = match (self.page, layout.stacked) {
                (_, true) => "Kept in data/wm.conf:",
                (TIME, false) => "Shown over the background, kept in data/wm.conf:",
                (MOTION, false) => "The background's motion, kept in data/wm.conf:",
                _ => "The desktop background, kept in data/wm.conf:",
            };
            grid.text_max(x, top, &format!("{}{}", title, more), w, theme.dialog);
            for (at, &id) in ids.iter().enumerate().skip(first).take(shown) {
                let Some((name, value)) = rows.get(id) else { continue };
                let chosen = !self.on_pages && self.row == id;
                let y = top + 1 + at - first;
                if chosen && id == FILE && !scene_row(config, FILE) && w > 12 {
                    let pos = self.file.cursor_chars();
                    let skip = pos.saturating_sub(w - 13);
                    let visible = value.chars().skip(skip).collect::<String>();
                    field(grid, y, &format!("{:<11} {}", name, visible), true);
                    cursor = Some((x + 12 + pos - skip, y));
                } else {
                    field(grid, y, &format!("{:<11} {}", name, value), chosen);
                }
            }
            let below = top + 1 + ids.len().saturating_sub(first).min(shown);
            if let Some(message) = &self.message {
                clip.notes(grid, x, below, &[message.as_str()], w, theme.accent);
            } else if layout.stacked && !self.on_pages && below + 1 < page.bottom() {
                if let Some((_, value)) = rows.get(self.row) {
                    if value.chars().count() + 12 > w {
                        if let Some((_, note)) = value.split_once("  ") { clip.notes(grid, x, below + 1, &[note], w, theme.header); }
                    }
                }
            }
        } else if self.page == SOUND {
            grid.text_max(x, top, if layout.stacked { "Sound levels · changes apply now" } else { "The levels, set at once through the shell (volume, mic):" }, w, theme.dialog);
            for (i, (name, value)) in self.sound_rows().iter().enumerate() {
                let chosen = !self.on_pages && self.sound_row == i;
                field(grid, top + 1 + i, &format!("{:<11} {}", name, value), chosen);
            }
            let below = top + 2 + SOUND_ROWS.len();
            let none = self.sound_note.clone().unwrap_or_else(|| String::from("The shell has not answered for the levels yet."));
            let lines = self.sound.as_ref().map_or([none, String::from("Kept in data/sound.conf, set again at the shell's start.")], |s| [s.lines[0].clone(), s.lines[1].clone()]);
            let mut next = clip.notes(grid, x, below, &[lines[0].as_str(), lines[1].as_str()], w, theme.dialog) + 1;
            if let Some(meter) = &self.meter { next = clip.notes(grid, x, next, &[meter.as_str(), METER_NOTE], w, theme.dialog) + 1; }
            // The shell's whole line, as it says where the levels are kept.
            if let Some(message) = &self.message { clip.notes(grid, x, next, &[message.as_str()], w, theme.accent); }
        } else if self.page == SCREEN {
            let (cw, ch) = crate::scale::cell(self.scale);
            let (cols, rows) = crate::scale::cells(self.scale, self.pixels);
            let offered: Vec<String> = self.scales().iter().map(|&c| self.scale_text(c)).collect();
            let (pw, ph) = crate::pointer::size(crate::pointer::percent(config.pointer, self.scale));
            grid.text_max(x, top, if layout.stacked { "Display, pointer and startup" } else { "wm's scale, pointer and start, kept in data/wm.conf:" }, w, theme.dialog);
            for (i, (name, value)) in self.screen_rows(config).iter().enumerate() {
                let chosen = !self.on_pages && self.screen_row == i;
                field(grid, top + 1 + i, &format!("{:<11} {}", name, value), chosen);
            }
            let mode = String::from("Mode: the first screen's from the next start, by the shell.");
            let boot = String::from("At boot: started by the shell once autorun.msh has ended.");
            let places = (self.desk.len() > 1).then(|| format!("{} screens: a place is set by the shell, in data/displays.txt.", self.desk.len()));
            let lines = [format!("The screen: {} × {} pixels.", self.pixels.0, self.pixels.1),
                         format!("At {}%: cells of {} × {} pixels, {} × {} of them.", self.scale, cw, ch, cols, rows),
                         format!("auto: the largest scale leaving {} × {} pixels at 100%.", crate::scale::AUTO_ROOM.0, crate::scale::AUTO_ROOM.1),
                         format!("Here: {}.", offered.join(", ")),
                         crate::scale::left_out_text(self.pixels),
                         String::from("Windows and the background's lines grow with the scale."),
                         format!("The pointer: {} × {} pixels; auto draws it at the scale.", pw, ph)];
            // On several screens the places come first; the scale's lines follow while they fit, the message last.
            let below = top + 2 + self.screen_count();
            let all: Vec<String> = [&mode, &boot].into_iter().chain(places.iter()).chain(lines.iter()).flat_map(|line| wrapped(line, w)).collect();
            let room = page.bottom().saturating_sub(below + usize::from(self.message.is_some()));
            let shown: Vec<&String> = all.iter().take(room).collect();
            for (i, line) in shown.iter().enumerate() { clip.text_max(grid, x, below + i, line, w, theme.dialog); }
            if let Some(message) = &self.message { clip.text_max(grid, x, below + shown.len(), message, w, theme.accent); }
        } else if self.page == KEYBOARD {
            grid.text_max(x, top, if layout.stacked { "Keyboard layout and switch" } else { "The keyboard, set at once through the shell (keymap):" }, w, theme.dialog);
            for (i, (name, value)) in self.keymap_rows().iter().enumerate() {
                let chosen = !self.on_pages && self.key_row == i;
                field(grid, top + 1 + i, &format!("{:<11} {}", name, value), chosen);
            }
            let lines = ["The switch changes the layout for the next keys; Caps Lock as the switch no longer locks capitals.",
                         "In the shell: keymap us|ru --switch both|ctrl-shift|alt-shift|caps|none"];
            let next = clip.notes(grid, x, top + 2 + KEYBOARD_ROWS.len(), &lines, w, theme.dialog);
            if let Some(message) = &self.message { clip.notes(grid, x, next + 1, &[message.as_str()], w, theme.accent); }
        } else if self.page == NETWORK {
            grid.text_max(x, top, if layout.stacked { "Network · tap to open" } else { "The network: each row opens what shows or sets it." }, w, theme.dialog);
            for (i, (name, command, what)) in NETWORK_ROWS.iter().enumerate() {
                let chosen = !self.on_pages && self.net_row == i;
                let line = if layout.stacked { format!("{:<11} {}", name, command) } else { format!("{:<11} {:<17} {}", name, command, what) };
                clip.text_padded(grid, x, top + 1 + i, &line, w, if chosen { theme.selected } else { theme.dialog });
            }
            let chosen = !self.on_pages && self.net_row == NAME_ROW;
            let now = self.machine.as_deref().map_or(String::from("(not read)"), |n| format!("now {}", n));
            let pos = self.hostname.cursor_chars();
            let skip = if chosen { pos.saturating_sub(w.saturating_sub(13)) } else { 0 };
            let name = self.hostname.as_str().chars().skip(skip).collect::<String>();
            let line = if layout.stacked && !name.is_empty() { format!("{:<11} {}", "Name", name) } else { format!("{:<11} {:<17} {}", "Name", name, now) };
            clip.text_padded(grid, x, top + 1 + NAME_ROW, &line, w, if chosen { theme.selected } else { theme.dialog });
            if chosen && w > 12 && top + 1 + NAME_ROW < page.bottom() { cursor = Some((x + 12 + pos - skip, top + 1 + NAME_ROW)); }
            let next = clip.notes(grid, x, top + 3 + NETWORK_ROWS.len(), &[&country_line(self.country.as_ref()), &crate::proxymode::page_line(self.proxy.as_deref())], w, theme.dialog);
            let lines = ["Wi-Fi goes through the 802.11 station of the network track (task 550). Until it runs, wifi says so; wifi --demo shows the program with a stand-in station. console passes the shell's commands to the shell; a change asks in its window."];
            let next = clip.notes(grid, x, next + 1, &lines, w, theme.dialog);
            if let Some(message) = &self.message { clip.notes(grid, x, next + 1, &[message.as_str()], w, theme.accent); }
        } else if self.page == DATE {
            let now = match self.now { Some(((y, mo, d), s)) => format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, mo, d, s / 3600, s / 60 % 60, s % 60), None => String::from("cannot be read") };
            let title = if layout.stacked { "" } else { "The clock, " };
            grid.text_max(x, top, &format!("{}{}: {}", title, zone_name(self.zone), now), w, theme.dialog);
            for (i, name) in CLOCK_ROWS.iter().enumerate() {
                let chosen = !self.on_pages && self.clock_row == i;
                let line = if i == SET { format!("[ {} ]  at once, through the shell", name) } else { format!("{:<11} {}", name, self.clock_value(i)) };
                field(grid, top + 1 + i, &line, chosen);
            }
            if let Some(message) = &self.message { clip.notes(grid, x, top + 2 + CLOCK_ROWS.len(), &[message.as_str()], w, theme.accent); }
        } else {
            let lines = self.page_text();
            for (i, line) in lines.iter().enumerate() { clip.text_max(grid, x, top + i, line, w, if i == 0 { theme.accent } else { theme.dialog }); }
            if let Some(message) = &self.message { clip.text_max(grid, x, top + 1 + lines.len(), message, w, theme.accent); }
        }
        if page.h > 0 { grid.restyle(Rect::new(x, top, w, 1), theme.header); }
        let (help, button) = (layout.help, layout.dismiss());
        let browser = self.browser.is_some();
        let (action, keys) = if browser { ("Tap to open", "Enter open   Backspace up") }
            else if self.on_pages { ("Tap a page or a row", "↑↓ pages   Enter select") }
            else if self.page == NETWORK && self.net_row == NAME_ROW { ("Type the machine name", "Enter save   Tab pages") }
            else if self.page == NETWORK { ("Tap to open", "Enter open   Tab pages") }
            else if self.page == DATE { ("← → or digits", "Enter set   Tab pages") }
            else if self.page == PICTURE && self.row == FILE && !scene_row(config, FILE) { ("Type a path or browse", "F3 browse   Enter open") }
            else { ("Tap or swipe a row", "↑↓ row  ←→ edit  Tab menu") };
        let width = button.x - help.x;
        grid.fill(help, ' ', theme.panel);
        if layout.stacked {
            grid.text_max(help.x, help.y, &format!("Esc  {}", action), width, theme.panel);
            grid.text_max(help.x, help.y + 1, keys, width, theme.header);
        } else {
            grid.text_max(help.x, help.y, &format!("{}    {}    Esc {}", action, keys, if browser { "back" } else { "close" }), width, theme.panel);
        }
        grid.fill(button, ' ', theme.menu_selected);
        grid.text_max(button.x, button.y, if browser { " [ Back ]" } else { " [ Close ]" }, button.w, theme.menu_selected);
        cursor
    }

    /// The pages to read: a first line that says so, then where the setting is made today.
    pub fn page_text(&self) -> Vec<String> {
        let lines: Vec<&str> = Vec::from(["To read: nothing is set on this page yet."]);
        lines.iter().map(|s| String::from(*s)).collect()
    }
}

// The next of `steps` from `now`: up or down (stopping at the ends), or on (0: back to the first after the last).
// The moving pattern's frames as the Frames row says them: auto with its time at this speed, or the time set.
fn frames(config: &Config) -> String {
    let say = |ms: u32| if ms >= 1000 && ms % 1000 == 0 { format!("every {} s", ms / 1000) } else { format!("every {} ms", ms) };
    match config.frame_ms {
        None => format!("auto: {}", say(500 / config.speed.clamp(1, 10) as u32)),
        Some(ms) => say(ms),
    }
}

// The step a click `at` cells into a row's value gives (100005-APP-0208): -1 on its `<` or a cell beside it, 1 on its
// `>` or a cell beside it; None elsewhere, or for a value without arrows.
fn arrow(value: &str, at: i64) -> Option<i32> {
    if !value.starts_with("< ") { return None; }
    let close = value.chars().position(|c| c == '>')? as i64;
    if (-1..=1).contains(&at) { Some(-1) } else if (close - 1..=close + 1).contains(&at) { Some(1) } else { None }
}

fn next<T: Copy + PartialOrd>(steps: &[T], now: T, step: i32) -> T {
    let (first, last) = (steps[0], steps[steps.len() - 1]);
    match step {
        s if s < 0 => steps.iter().rev().find(|&&v| v < now).copied().unwrap_or(first),
        s if s > 0 => steps.iter().find(|&&v| v > now).copied().unwrap_or(last),
        _ => steps.iter().find(|&&v| v > now).copied().unwrap_or(first),
    }
}
