//! The desktop background of `wm` (000-APP-0047, 000-APP-0050), as `data/wm.conf` chooses it: the dim `░` cells as
//! before (`none`), a moving low-contrast pattern of one of four kinds (`abstract`, the default), an image (BMP, PNG,
//! GIF or JPEG) or the image lit and dimmed by the moving pattern (`combined`, 000-APP-0100), with the time, the
//! date and the CPU load drawn over it, pale. The pattern's speed, contrast and
//! complexity and the information's brightness are set too. It is drawn into a frame of pixels that `wm` copies to the
//! desktop's cells nothing covers. Host-tested in tests/wm_host.rs. `aquarium` (000-APP-0171) is a reef of fish drawn
//! in glyphs, one a cell, under the windows; the information is drawn over its glyphs, outlined, with no box.
use crate::aquarium::{self, Aquarium};
use crate::{bmp, gif, jpegdec, png, webp};
use alloc::{format, string::String, vec, vec::Vec};

/// Where `wm` keeps the configuration, among the user's files.
pub const FILE: &str = "data/wm.conf";

/// `Combined`: the image, made brighter and darker where the pattern is (000-APP-0100). `Aquarium`: the reef
/// (000-APP-0171).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picture { None, Abstract, Image(String), Combined(String), Aquarium }

impl Picture {
    /// The image's file, alone or under the pattern.
    pub fn file(&self) -> Option<&str> { match self { Picture::Image(f) | Picture::Combined(f) => Some(f), _ => None } }
    /// The same kind with the image `file`: under the pattern if it was, else alone.
    pub fn with_file(&self, file: String) -> Picture { if matches!(self, Picture::Combined(_)) { Picture::Combined(file) } else { Picture::Image(file) } }
}

/// The abstract pattern's kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern { Waves, Rings, Aurora, Blobs }

pub const PATTERNS: [(&str, Pattern); 4] = [("waves", Pattern::Waves), ("rings", Pattern::Rings), ("aurora", Pattern::Aurora), ("blobs", Pattern::Blobs)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place { TopLeft, TopRight, Center, BottomLeft, BottomRight }

/// How the time and the load are drawn (000-APP-0069): digits and a graph, or a dial with hands and gauges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face { Digital, Analog }

pub const FACES: [(&str, Face); 2] = [("digital", Face::Digital), ("analog", Face::Analog)];

/// Whether wm draws the desk of every screen and lends it to the compositor (177-APP-0094, `display.wit` 1.7): `auto`
/// with more than one screen; `always` with one too; `off` never, the others showing the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lend { Auto, Always, Off }

pub const LENDS: [(&str, Lend); 3] = [("auto", Lend::Auto), ("always", Lend::Always), ("off", Lend::Off)];

impl Lend {
    /// Whether a desk of `screens` screens is lent.
    pub fn lends(self, screens: usize) -> bool { match self { Lend::Auto => screens > 1, Lend::Always => screens > 0, Lend::Off => false } }
}

const PLACES: [(&str, Place); 5] = [("top-left", Place::TopLeft), ("top-right", Place::TopRight), ("center", Place::Center), ("bottom-left", Place::BottomLeft), ("bottom-right", Place::BottomRight)];

/// The ranges of the numbers: the pattern's speed (1: two pixels a second across a screen 1024 pixels wide), its
/// contrast and its complexity, and the information's brightness (percent).
pub const SPEED: (u8, u8) = (1, 50);
pub const CONTRAST: (u8, u8) = (0, 100);
pub const COMPLEXITY: (u8, u8) = (1, 5);
pub const INFO: (u8, u8) = (0, 100);
/// The sizes of the time's digits and of the other lines, in percent of their first size (000-APP-0068).
pub const TIME_SIZES: [u16; 8] = [50, 75, 100, 125, 150, 200, 250, 300];
pub const TEXT_SIZES: [u16; 6] = [50, 100, 150, 200, 250, 300];
/// The time between the moving pattern's frames, in ms, when it is set rather than `auto` (MOB's ask for the H5, whose
/// one buffer is scanned out while it is written): fewer frames tear less often; the pattern keeps its pace.
pub const FRAME_MS: (u32, u32) = (50, 60_000);

/// What the background shows. `None` shows nothing over the `░` cells, whatever `show` says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub picture: Picture, pub pattern: Pattern, pub speed: u8, pub contrast: u8, pub complexity: u8, pub info: u8,
    pub time: bool, pub date: bool, pub cpu: bool, pub memory: bool, pub net: bool, pub place: Place,
    /// The battery's charge and minutes (211-APP-0070); off unless chosen, as the top bar shows it too.
    pub battery: bool,
    /// The time's seconds (000-APP-0068), and the sizes of the time and of the other lines, in percent.
    pub seconds: bool, pub time_size: u16, pub text_size: u16,
    /// Digits and a graph, or a dial and gauges (000-APP-0069).
    pub face: Face,
    /// wm's scale in percent (000-APP-0061); None: `auto`, chosen from the screen at each start.
    pub scale: Option<u16>,
    /// The pointer's size in percent of its 8 × 12 arrow, None: `auto`, at wm's scale; its colour, an index into
    /// `crate::pointer::COLOURS` (000-APP-0061).
    pub pointer: Option<u16>, pub pointer_colour: usize,
    /// The ms between the moving pattern's frames; None: `auto`, 500 / speed.
    pub frame_ms: Option<u32>,
    /// The aquarium's motion, camera speed, fish, brightness, frames a second, pause and seed (000-APP-0171).
    pub aquarium: aquarium::Settings,
    /// The desk over every screen lent to the compositor (177-APP-0094).
    pub desk: Lend,
    /// wm started by the shell at each boot, after autorun.msh (000-APP-0178); the shell reads it, wm keeps it.
    pub desktop: bool,
    /// Touch mode (100005-APP-0197): the launcher's icon and targets a finger hits.
    pub touch: crate::launcher::Touch,
    /// The programs pinned to the desk (100005-APP-0203).
    pub shortcuts: Vec<crate::shortcuts::Shortcut>,
    /// The share of the wallpaper visible through an idle shortcut, in percent.
    pub icon_transparency: u8,
    /// wm's bars, windows and controls kept clear of the notch and the rounded corners (100005-APP-0198): on by default,
    /// with the board's safe area or `safe_insets`.
    pub safe_area: bool,
    /// The safe area given by hand, in pixels as the screen stands: the top, right, bottom and left insets and the
    /// corners' radius; None: the board's.
    pub safe_insets: Option<crate::screens::Edges>,
    /// The programs given a whole screen they ask for without wm's question (100005-APP-0213), by the name the kernel's
    /// task list gives them; the owner's, written in data/wm.conf by hand alone.
    pub whole: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self { picture: Picture::Abstract, pattern: Pattern::Waves, speed: 1, contrast: 20, complexity: 2, info: 30, time: true, date: true, cpu: true, memory: true, net: false, place: Place::BottomRight,
               battery: false, seconds: true, time_size: 100, text_size: 100, face: Face::Digital, scale: None, pointer: None, pointer_colour: 0, frame_ms: None,
               aquarium: aquarium::Settings::default(), desk: Lend::Auto, desktop: false, touch: crate::launcher::Touch::Auto, shortcuts: Vec::new(), icon_transparency: 0,
               safe_area: true, safe_insets: None, whole: Vec::new() }
    }
}

/// Built-in wallpaper actions. They change the existing configuration without launching another program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset { Aquarium, Text, Blobs }

impl Config {
    pub fn apply_preset(&mut self, preset: Preset) {
        match preset {
            Preset::Aquarium => {
                self.picture = Picture::Aquarium;
                let a = &mut self.aquarium;
                a.motion = aquarium::Motion::FishEye;
                a.follow = aquarium::Follow::Auto;
                a.steer = aquarium::Steering::Forward;
                a.horizon = aquarium::Horizon::Level;
                a.paused = false;
                if a.speed == 0 { a.speed = 5; }
                if a.fish_cap == Some(0) { a.fish_cap = Some(8); }
                a.water = true;
                a.sand = true;
                a.beams = 100;
                a.brightness = 90;
                a.detail = aquarium::Detail::High;
            }
            Preset::Text => {
                self.picture = Picture::Abstract;
                self.pattern = Pattern::Waves;
                self.speed = 1;
                self.contrast = 0;
                self.face = Face::Digital;
                self.time = true;
                self.date = true;
                self.cpu = true;
                self.memory = true;
                self.net = true;
                self.info = 75;
                self.place = Place::BottomRight;
            }
            Preset::Blobs => {
                self.picture = Picture::Abstract;
                self.pattern = Pattern::Blobs;
                self.speed = SPEED.1;
                self.frame_ms = None;
                self.contrast = 40;
                self.complexity = 3;
            }
        }
    }

    /// Defaults for a POCO with no saved configuration (100005-KRN-0385).
    pub fn phone_defaults() -> Self {
        let aquarium = aquarium::Settings {
            motion: aquarium::Motion::Showcase, fps: 12, fish_cap: Some(8), beams: 70,
            show: aquarium::Showtimes { anemone: 16, travel: 25, fish: 18, blend: 4 },
            ..aquarium::Settings::default()
        };
        Self { picture: Picture::Aquarium, aquarium, desktop: true, desk: Lend::Always, cpu: false, memory: false, ..Self::default() }
    }

    /// `key = value` lines (or parts of a line between `;`), `#` starting a comment: `background = none | abstract |
    /// image <file> | combined <file>`, `pattern = waves | rings | aurora | blobs`, `speed = 1..50`, `contrast = 0..100`,
    /// `complexity = 1..5`, `info = 0..100`, `show = time, seconds, date, cpu, memory, battery, net` (or `none`; a file that never
    /// names `memory` or `seconds`, written before it could be chosen, shows it, 000-APP-0064, 000-APP-0068),
    /// `time-size = 50 | 75 | 100 | … | 300`, `text-size = 50 | 100 | … | 300` (percent), `face = digital | analog`,
    /// `place = top-left | top-right | center | bottom-left | bottom-right`, `scale = auto | 100 | 150 | … | 600`,
    /// `pointer = auto | 100 | 150 | … | 800`, `pointer-colour = white | black | yellow | …` (wm's, 000-APP-0061),
    /// `frame-ms = auto | 50..60000` (the time between the moving pattern's frames); the aquarium's (000-APP-0171)
    /// `aquarium-lens = fisheye | normal` for first person (205-MOB-0023),
    /// `aquarium-motion = aquarium | travel | fish-eye | showcase`, `aquarium-speed = 0..10`, `aquarium-fish = 1..5`,
    /// `aquarium-brightness = 10..100`, `aquarium-fps = 5..20`, `aquarium-animation = on | paused`, `aquarium-seed =
    /// random | 0..4294967295`; `aquarium-follow = auto | 1..` and `aquarium-showcase-anemone | -travel | -fish = 10..600`,
    /// `aquarium-showcase-blend = 2..30` (seconds, 000-APP-0172); `aquarium-intelligence = off | on`, `aquarium-brain =
    /// cpu | npu`, `aquarium-brain-rate = 1..10` (each fish's decisions a second) and `aquarium-brain-budget = 250..5000`
    /// (µs a step, 000-APP-0174); `aquarium-water = on | off` and `aquarium-sand = on | off` (000-APP-0175);
    /// `aquarium-palette = bright | soft` (000-APP-0181, bright when not said); `aquarium-fish-cap = auto | 0..32`,
    /// `aquarium-beams = 0..100` (of each hundred) and `aquarium-detail = low | normal | high` (000-APP-0180);
    /// `aquarium-steer = off | tilt-forward | tilt-back` (100005-APP-0206); `aquarium-always-swim = on | off`; `aquarium-horizon = screen | level`
    /// (100005-APP-0214); `desk = auto | always | off` (177-APP-0094); `desktop = on | off` (000-APP-0178: the shell starts wm at each boot); `touch = auto | on
    /// | off` (100005-APP-0197) and `shortcuts = none | label: command, …` (100005-APP-0203); `safe-area = on | off` and
    /// `safe-insets = auto | top right bottom left radius` (pixels, 100005-APP-0198); `whole-screen = none | name, …`
    /// (100005-APP-0213: the programs given a whole screen without wm's question).
    /// What is not said stays the default; each part not understood is named in the second value.
    pub fn parse(text: &str) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        let mut none = false; // `show = none`: nothing shown, the memory neither
        let number = |value: &str, (lo, hi): (u8, u8)| value.trim_end_matches('%').trim_end().parse::<u8>().ok().filter(|n| (lo..=hi).contains(n));
        for (index, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("");
            let number_of_line = index + 1;
            for part in line.split(';').map(str::trim).filter(|p| !p.is_empty()) {
                let Some((key, value)) = part.split_once('=') else { problems.push(format!("line {}: no '='", number_of_line)); continue };
                let (key, value) = (key.trim(), value.trim());
                let mut wrong = |what: &str| problems.push(format!("line {}: {}", number_of_line, what));
                match key {
                    "background" => {
                        let (kind, rest) = value.split_once(char::is_whitespace).map_or((value, ""), |(k, r)| (k, r.trim()));
                        match (kind, rest) {
                            ("none", "") => config.picture = Picture::None,
                            ("abstract", "") => config.picture = Picture::Abstract,
                            ("image", file) if !file.is_empty() => config.picture = Picture::Image(String::from(file)),
                            ("combined", file) if !file.is_empty() => config.picture = Picture::Combined(String::from(file)),
                            ("aquarium", "") => config.picture = Picture::Aquarium,
                            _ => wrong("background is none, abstract, image <file>, combined <file> or aquarium"),
                        }
                    }
                    "pattern" => match PATTERNS.iter().find(|p| p.0 == value) {
                        Some(&(_, pattern)) => config.pattern = pattern,
                        None => wrong("pattern is waves, rings, aurora or blobs"),
                    },
                    "speed" => match number(value, SPEED) { Some(n) => config.speed = n, None => wrong("speed is 1 to 50") },
                    "contrast" => match number(value, CONTRAST) { Some(n) => config.contrast = n, None => wrong("contrast is 0 to 100") },
                    "complexity" => match number(value, COMPLEXITY) { Some(n) => config.complexity = n, None => wrong("complexity is 1 to 5") },
                    "info" => match number(value, INFO) { Some(n) => config.info = n, None => wrong("info (its brightness) is 0 to 100") },
                    "show" => {
                        let words: Vec<&str> = value.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
                        match words.iter().find(|w| !["time", "seconds", "date", "cpu", "memory", "battery", "net", "none"].contains(w)) {
                            Some(word) => wrong(&format!("show takes time, seconds, date, cpu, memory, battery, net or none, not {}", word)),
                            None => {
                                [config.time, config.seconds, config.date, config.cpu, config.memory, config.battery, config.net] =
                                    ["time", "seconds", "date", "cpu", "memory", "battery", "net"].map(|name| words.contains(&name));
                                none = words.contains(&"none");
                            }
                        }
                    }
                    "time-size" | "text-size" => {
                        let sizes: &[u16] = if key == "time-size" { &TIME_SIZES } else { &TEXT_SIZES };
                        match value.trim_end_matches('%').trim_end().parse::<u16>().ok().filter(|n| sizes.contains(n)) {
                            Some(n) => if key == "time-size" { config.time_size = n } else { config.text_size = n },
                            None => wrong(&format!("{} is {}", key, sizes.iter().map(|s| format!("{}", s)).collect::<Vec<_>>().join(", "))),
                        }
                    }
                    "face" => match FACES.iter().find(|f| f.0 == value) {
                        Some(&(_, face)) => config.face = face,
                        None => wrong("face is digital or analog"),
                    },
                    "place" => match PLACES.iter().find(|p| p.0 == value) {
                        Some(&(_, place)) => config.place = place,
                        None => wrong("place is top-left, top-right, center, bottom-left or bottom-right"),
                    },
                    "scale" => match value.trim_end_matches('%').trim_end() {
                        "auto" => config.scale = None,
                        n => match n.parse::<u16>().ok().filter(|n| crate::scale::SCALES.contains(n)) {
                            Some(n) => config.scale = Some(n),
                            None => wrong("scale is auto, 100, 150, 200, 250, 300, 400, 500 or 600"),
                        },
                    },
                    "pointer" => match value.trim_end_matches('%').trim_end() {
                        "auto" => config.pointer = None,
                        "none" => config.pointer = Some(crate::pointer::NONE),
                        n => match n.parse::<u16>().ok().filter(|n| crate::pointer::SIZES.contains(n)) {
                            Some(n) => config.pointer = Some(n),
                            None => wrong("pointer is auto, 100, 150, 200, 250, 300, 400, 500, 600, 800 or none"),
                        },
                    },
                    "frame-ms" => match value {
                        "auto" => config.frame_ms = None,
                        n => match n.parse::<u32>().ok().filter(|n| (FRAME_MS.0..=FRAME_MS.1).contains(n)) {
                            Some(n) => config.frame_ms = Some(n),
                            None => wrong("frame-ms is auto or 50 to 60000"),
                        },
                    },
                    "aquarium-motion" => match aquarium::MOTIONS.iter().find(|m| m.0 == value) {
                        Some(&(_, motion)) => config.aquarium.motion = motion,
                        None => wrong("aquarium-motion is aquarium, travel, fish-eye or showcase"),
                    },
                    "aquarium-follow" => match value {
                        "auto" => config.aquarium.follow = aquarium::Follow::Auto,
                        n => match n.parse::<u32>() {
                            Ok(n) if n > 0 => config.aquarium.follow = aquarium::Follow::Number(n),
                            _ => wrong("aquarium-follow is auto or a fish's number, 1 or more"),
                        },
                    },
                    "aquarium-showcase-anemone" | "aquarium-showcase-travel" | "aquarium-showcase-fish" | "aquarium-showcase-blend" => {
                        let blend = key.ends_with("blend");
                        let (lo, hi) = if blend { aquarium::BLEND_S } else { aquarium::PHASE_S };
                        match value.trim_end_matches('s').trim_end().parse::<u16>().ok().filter(|n| (lo..=hi).contains(n)) {
                            Some(n) => {
                                let show = &mut config.aquarium.show;
                                *match &key[18..] { "anemone" => &mut show.anemone, "travel" => &mut show.travel, "fish" => &mut show.fish, _ => &mut show.blend } = n;
                            }
                            None => wrong(&format!("{} is {} to {} seconds", key, lo, hi)),
                        }
                    }
                    "aquarium-speed" => match number(value, aquarium::SPEED) { Some(n) => config.aquarium.speed = n, None => wrong("aquarium-speed is 0 to 10") },
                    "aquarium-fish" => match number(value, aquarium::DENSITY) { Some(n) => config.aquarium.density = n, None => wrong("aquarium-fish is 1 to 5") },
                    "aquarium-brightness" => match number(value, aquarium::BRIGHTNESS) { Some(n) => config.aquarium.brightness = n, None => wrong("aquarium-brightness is 10 to 100") },
                    "aquarium-fps" => match number(value, aquarium::FPS) { Some(n) => config.aquarium.fps = n, None => wrong("aquarium-fps is 5 to 20") },
                    "aquarium-animation" => match value {
                        "on" => config.aquarium.paused = false,
                        "paused" => config.aquarium.paused = true,
                        _ => wrong("aquarium-animation is on or paused"),
                    },
                    "aquarium-seed" => match value {
                        "random" => config.aquarium.seed = None,
                        n => match n.parse::<u32>() {
                            Ok(n) => config.aquarium.seed = Some(n),
                            Err(_) => wrong("aquarium-seed is random or 0 to 4294967295"),
                        },
                    },
                    "aquarium-water" | "aquarium-sand" => match value {
                        "on" | "off" => *if key == "aquarium-water" { &mut config.aquarium.water } else { &mut config.aquarium.sand } = value == "on",
                        _ => wrong(if key == "aquarium-water" { "aquarium-water is on or off" } else { "aquarium-sand is on or off" }),
                    },
                    "aquarium-palette" => match aquarium::Palette::parse(value) {
                        Some(palette) => config.aquarium.palette = palette,
                        None => wrong("aquarium-palette is bright or soft"),
                    },
                    "aquarium-fish-cap" => match value {
                        "auto" => config.aquarium.fish_cap = None,
                        n => match number(n, aquarium::FISH_CAP) { Some(n) => config.aquarium.fish_cap = Some(n), None => wrong("aquarium-fish-cap is auto or 0 to 32") },
                    },
                    "aquarium-beams" => match number(value, aquarium::BEAMS) { Some(n) => config.aquarium.beams = n, None => wrong("aquarium-beams is 0 to 100 of each hundred") },
                    "aquarium-lens" => match value {
                        "fisheye" => config.aquarium.lens = aquarium::Lens::Fisheye,
                        "normal" => config.aquarium.lens = aquarium::Lens::Normal,
                        _ => wrong("aquarium-lens is fisheye or normal"),
                    },
                    "aquarium-detail" => match aquarium::Detail::parse(value) {
                        Some(detail) => config.aquarium.detail = detail,
                        None => wrong("aquarium-detail is low, normal or high"),
                    },
                    "aquarium-steer" => match aquarium::Steering::parse(value) {
                        Some(steer) => config.aquarium.steer = steer,
                        None => wrong("aquarium-steer is off, tilt-forward or tilt-back"),
                    },
                    "aquarium-always-swim" => match value {
                        "on" | "off" => config.aquarium.always_swim = value == "on",
                        _ => wrong("aquarium-always-swim is on or off"),
                    },
                    "aquarium-horizon" => match aquarium::Horizon::parse(value) {
                        Some(horizon) => config.aquarium.horizon = horizon,
                        None => wrong("aquarium-horizon is screen or level"),
                    },
                    "aquarium-intelligence" => match value {
                        "off" => config.aquarium.intelligence = false,
                        "on" => config.aquarium.intelligence = true,
                        _ => wrong("aquarium-intelligence is off or on"),
                    },
                    "aquarium-brain" => match aquarium::brain::BACKENDS.iter().find(|b| b.0 == value) {
                        Some(&(_, backend)) => config.aquarium.brain = backend,
                        None => wrong("aquarium-brain is cpu or npu"),
                    },
                    "aquarium-brain-rate" => match number(value, aquarium::brain::RATES) {
                        Some(n) => config.aquarium.brain_rate = n,
                        None => wrong("aquarium-brain-rate is 1 to 10 decisions a second for each fish"),
                    },
                    "aquarium-brain-budget" => {
                        let (lo, hi) = aquarium::brain::BUDGETS_US;
                        match value.trim_end_matches("us").trim_end().parse::<u16>().ok().filter(|n| (lo..=hi).contains(n)) {
                            Some(n) => config.aquarium.brain_budget = n,
                            None => wrong("aquarium-brain-budget is 250 to 5000 us a step"),
                        }
                    }
                    "desktop" => match value {
                        "on" => config.desktop = true,
                        "off" => config.desktop = false,
                        _ => wrong("desktop is on or off"),
                    },
                    "touch" => match crate::launcher::TOUCHES.iter().find(|t| t.0 == value) {
                        Some(&(_, touch)) => config.touch = touch,
                        None => wrong("touch is auto, on or off"),
                    },
                    "safe-area" => match value {
                        "on" => config.safe_area = true,
                        "off" => config.safe_area = false,
                        _ => wrong("safe-area is on or off"),
                    },
                    "safe-insets" => match insets(value) {
                        Some(edges) => config.safe_insets = edges,
                        None => wrong("safe-insets is auto or five numbers of pixels: top right bottom left radius"),
                    },
                    "icon-transparency" => match number(value, (0, 100)) {
                        Some(n) if n % 25 == 0 => config.icon_transparency = n,
                        _ => wrong("icon-transparency is 0, 25, 50, 75 or 100"),
                    },
                    "shortcuts" => match crate::shortcuts::parse(value) {
                        Ok(list) => config.shortcuts = list,
                        Err(why) => wrong(&why),
                    },
                    "whole-screen" => match whole_list(value) {
                        Some(list) => config.whole = list,
                        None => wrong("whole-screen is none or programs' names (1 to 16 letters, digits, - or _), split by commas"),
                    },
                    "desk" => match LENDS.iter().find(|l| l.0 == value) {
                        Some(&(_, lend)) => config.desk = lend,
                        None => wrong("desk is auto, always or off"),
                    },
                    "pointer-colour" => match crate::pointer::COLOURS.iter().position(|c| c.0 == value) {
                        Some(n) => config.pointer_colour = n,
                        None => wrong("pointer-colour is white, black, yellow, orange, red, green, cyan or magenta"),
                    },
                    _ => wrong(&format!("unknown key {}", key)),
                }
            }
        }
        // `show` from before `memory` could be chosen (000-APP-0064): the memory shown, as the default does.
        if !none && !text.contains("memory") { config.memory = true; }
        // The same for the seconds (000-APP-0068): the time had them from 000-APP-0064 on.
        if !none && !text.contains("seconds") { config.seconds = true; }
        (config, problems)
    }

    /// The configuration as `parse` reads it back.
    pub fn format(&self) -> String {
        let picture = match &self.picture { Picture::None => String::from("none"), Picture::Abstract => String::from("abstract"), Picture::Image(file) => format!("image {}", file),
                                            Picture::Combined(file) => format!("combined {}", file), Picture::Aquarium => String::from("aquarium") };
        let a = &self.aquarium;
        let motion = aquarium::MOTIONS.iter().find(|m| m.1 == a.motion).map_or("aquarium", |m| m.0);
        let shown: Vec<&str> = [(self.time, "time"), (self.seconds, "seconds"), (self.date, "date"), (self.cpu, "cpu"), (self.memory, "memory"), (self.battery, "battery"), (self.net, "net")].iter().filter(|s| s.0).map(|s| s.1).collect();
        let place = PLACES.iter().find(|p| p.1 == self.place).map_or("bottom-right", |p| p.0);
        let pattern = PATTERNS.iter().find(|p| p.1 == self.pattern).map_or("waves", |p| p.0);
        let scale = self.scale.map_or(String::from("auto"), |s| format!("{}", s));
        let pointer = match self.pointer { None => String::from("auto"), Some(crate::pointer::NONE) => String::from("none"), Some(s) => format!("{}", s) };
        let colour = crate::pointer::COLOURS.get(self.pointer_colour).map_or("white", |c| c.0);
        format!("# wm's desktop background (000-APP-0047, 000-APP-0050), scale and pointer (000-APP-0061)\n\
                 # background = none | abstract | image <file> (BMP, PNG, GIF, WebP or JPEG) | combined <file> (the image under the pattern) | aquarium\n\
                 # pattern = waves | rings | aurora | blobs; speed = 1..50; complexity = 1..5; info = 0..100 (the brightness of what is shown)\n\
                 # frame-ms = auto | 50..60000 (the ms between the moving pattern's frames; auto: 500 / speed; more: fewer frames, the same pace)\n\
                 # contrast = 0..100 (combined: the image's brightness from 100 - contrast to 100 + contrast percent)\n\
                 # show = time, seconds, date, cpu, memory, battery, net | none; place = top-left | top-right | center | bottom-left | bottom-right\n\
                 # time-size = 50 | 75 | 100 | 125 | 150 | 200 | 250 | 300; text-size = 50 | 100 | 150 | 200 | 250 | 300 (percent)\n\
                 # face = digital | analog (a dial with hands, and gauges of the CPU load, the memory in use and the battery)\n\
                 # scale = auto | 100 | 150 | 200 | 250 | 300 | 400 | 500 | 600 (percent; auto: from the screen at each start)\n\
                 # pointer = auto | 100 | 150 | 200 | 250 | 300 | 400 | 500 | 600 | 800 | none (percent of 8 x 12; auto: at the scale; none: not drawn)\n\
                 # pointer-colour = white | black | yellow | orange | red | green | cyan | magenta\n\
                 # aquarium-lens = fisheye (wide) | normal (perspective) in first person, including Showcase\n\
                 # aquarium-motion = aquarium (the camera stays at the anemone) | travel (it swims on, stopping at each anemone)\n\
                 #   | fish-eye (through a fish's eyes) | showcase (an anemone, the journey and a fish's eyes in turn)\n\
                 # aquarium-speed = 0..10 (the camera's; 5 the reef's own pace, 0 holds it); aquarium-fish = 1..5\n\
                 # aquarium-brightness = 10..100; aquarium-fps = 5..20; aquarium-animation = on | paused\n\
                 # aquarium-seed = random (a new reef at each start, logged) | 0..4294967295 (the same reef each time)\n\
                 # aquarium-follow = auto (the nearest fish) | N (the fish wm logged as number N)\n\
                 # aquarium-showcase-anemone, -travel, -fish = 10..600; aquarium-showcase-blend = 2..30 (seconds)\n\
                 # aquarium-intelligence = off (the fish steer by their rules) | on (a steering model, at its cost); aquarium-brain = cpu | npu\n\
                 # aquarium-brain-rate = 1..10 (each fish's decisions a second); aquarium-brain-budget = 250..5000 (us a step for them)\n\
                 # aquarium-water = on | off (black water); aquarium-sand = on | off (the water's colour over the sea floor)\n\
                 # aquarium-palette = bright (deeper water between the beams) | soft (brighter light over all the water)\n\
                 # aquarium-fish-cap = auto (as many as aquarium-fish brings) | 0..32 (at most that many fish)\n\
                 # aquarium-beams = 0..100 (of each hundred of the light's beams, each with its pool on the sand); aquarium-detail = low | normal | high (the fish's points)\n\
                 # aquarium-steer = off | tilt-forward (the phone held 45 degrees forward, sitting) | tilt-back (45 degrees back, lying):\n\
                 #   its tilt steers the fish in fish-eye and the camera in travel, and the shrimp they eat are counted\n\
                 # aquarium-always-swim = on | off (swim through turns and pass anemones while steering)\n\
                 # aquarium-horizon = screen (along the screen) | level (level with the ground as the phone turns, by its tilt sensor)\n\
                 # desk = auto (with more than one screen, wm draws them all as one desk) | always (with one too) | off (the others show the first)\n\
                 # desktop = on (the shell starts wm at each boot, after autorun.msh) | off (the shell's prompt; wm when typed)\n\
                 # touch = auto (on when the screen's own panel stands upright, as a phone's) | on | off: the launcher's icon, large targets\n\
                 # shortcuts = none | label: command, ... (the programs pinned to the desk by holding them in the launcher)\n\
                 # safe-area = on (wm's bars, windows and controls clear of the notch and the rounded corners) | off (the whole screen)\n\
                 # safe-insets = auto (the board's) | top right bottom left radius (pixels as the screen stands, given by hand)\n\
                 # whole-screen = none | name, ... (programs given a whole screen they ask for without wm's question, by their task's name; set here alone)\n\
                 background = {}\npattern = {}\nspeed = {}\ncontrast = {}\ncomplexity = {}\ninfo = {}\nshow = {}\ntime-size = {}\ntext-size = {}\nface = {}\nplace = {}\nframe-ms = {}\nscale = {}\n\
                 pointer = {}\npointer-colour = {}\naquarium-lens = {}\naquarium-motion = {}\naquarium-speed = {}\naquarium-fish = {}\naquarium-brightness = {}\naquarium-fps = {}\n\
                 aquarium-animation = {}\naquarium-seed = {}\naquarium-follow = {}\naquarium-showcase-anemone = {}\naquarium-showcase-travel = {}\n\
                 aquarium-showcase-fish = {}\naquarium-showcase-blend = {}\naquarium-intelligence = {}\naquarium-brain = {}\n\
                 aquarium-brain-rate = {}\naquarium-brain-budget = {}\naquarium-water = {}\naquarium-sand = {}\naquarium-palette = {}\naquarium-fish-cap = {}\naquarium-beams = {}\n\
                 aquarium-detail = {}\naquarium-steer = {}\naquarium-always-swim = {}\naquarium-horizon = {}\ndesk = {}\ndesktop = {}\ntouch = {}\nshortcuts = {}\nicon-transparency = {}\nsafe-area = {}\nsafe-insets = {}\nwhole-screen = {}\n",
                picture, pattern, self.speed, self.contrast, self.complexity, self.info, if shown.is_empty() { String::from("none") } else { shown.join(", ") },
                self.time_size, self.text_size, FACES.iter().find(|f| f.1 == self.face).map_or("digital", |f| f.0), place,
                self.frame_ms.map_or(String::from("auto"), |ms| format!("{}", ms)), scale,
                pointer, colour, a.lens.name(), motion, a.speed, a.density, a.brightness, a.fps, if a.paused { "paused" } else { "on" },
                a.seed.map_or(String::from("random"), |s| format!("{}", s)), match a.follow { aquarium::Follow::Auto => String::from("auto"), aquarium::Follow::Number(n) => format!("{}", n) },
                a.show.anemone, a.show.travel, a.show.fish, a.show.blend, if a.intelligence { "on" } else { "off" }, a.brain.name(), a.brain_rate, a.brain_budget,
                if a.water { "on" } else { "off" }, if a.sand { "on" } else { "off" }, a.palette.name(),
                a.fish_cap.map_or(String::from("auto"), |n| format!("{}", n)), a.beams, a.detail.name(), a.steer.name(), if a.always_swim { "on" } else { "off" }, a.horizon.name(), LENDS.iter().find(|l| l.1 == self.desk).map_or("auto", |l| l.0),
                if self.desktop { "on" } else { "off" }, crate::launcher::TOUCHES.iter().find(|t| t.1 == self.touch).map_or("auto", |t| t.0),
                crate::shortcuts::format(&self.shortcuts), self.icon_transparency, if self.safe_area { "on" } else { "off" },
                self.safe_insets.map_or(String::from("auto"), |e| format!("{} {} {} {} {}", e[0], e[1], e[2], e[3], e[4])),
                if self.whole.is_empty() { String::from("none") } else { self.whole.join(", ") })
    }

    /// Whether program `name` (its task's name) gets a whole screen without wm's question (100005-APP-0213).
    pub fn whole_listed(&self, name: &str) -> bool { self.whole.iter().any(|w| w == name) }

    /// The safe area in force (100005-APP-0198): None when off; else the one given by hand, or the board's.
    pub fn safe_edges(&self, board: Option<crate::screens::Edges>) -> Option<crate::screens::Edges> {
        if self.safe_area { self.safe_insets.or(board) } else { None }
    }
}

// `whole-screen`'s value: none, or names as the kernel gives tasks (at most 16 bytes, abi's NAME_MAX), split by commas.
fn whole_list(value: &str) -> Option<Vec<String>> {
    if value == "none" { return Some(Vec::new()); }
    value.split(',').map(str::trim).map(|n| (!n.is_empty() && n.len() <= 16 && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| String::from(n))).collect()
}

// `safe-insets`' value: auto (None) or five numbers of pixels.
fn insets(value: &str) -> Option<Option<crate::screens::Edges>> {
    if value == "auto" { return Some(None); }
    let numbers: Vec<u16> = value.split_whitespace().map(|n| n.parse().ok()).collect::<Option<Vec<u16>>>()?;
    let edges: crate::screens::Edges = numbers.try_into().ok()?;
    Some(Some(edges))
}

/// The pattern's darkest and lightest colours at the default contrast: the desktop's own blue, little apart.
pub const DARK: u32 = 0x10_1A_24;
pub const LIGHT: u32 = 0x24_38_4C;
// The pattern's middle colour, and how far its ends lie from it at contrast 100, by channel.
const MID: u32 = 0x1A_29_38;
const REACH: [i32; 3] = [50, 75, 100];
// The information's colour at brightness 100, and its shadow's.
const BRIGHT: u32 = 0xC8_D8_E8;
const SHADE: u32 = 0x08_0E_14;
/// A frame pixel the aquarium shows through, around the information drawn over it (000-APP-0171): no colour has the top
/// byte set.
pub const CLEAR: u32 = 0xFF00_0000;
/// One sine period of the table.
const PERIOD: usize = 1024;

// A sine over PERIOD steps in -127..=127 (Bhaskara I's approximation, within about 1 %).
const SINE: [i16; PERIOD] = {
    let mut table = [0i16; PERIOD];
    let mut i = 0;
    while i < PERIOD {
        let x = ((i % (PERIOD / 2)) * 180 / (PERIOD / 2)) as i64; // degrees in the half period
        let p = x * (180 - x);
        let value = (4 * p * 127 / (40_500 - p)) as i16;
        table[i] = if i < PERIOD / 2 { value } else { -value };
        i += 1;
    }
    table
};

// The table at `i` (wrapped: a step back from 0 is the period's last).
fn at(i: usize) -> i32 { SINE[i % PERIOD] as i32 }

fn mix(a: u32, b: u32, k: u32) -> u32 {
    let channel = |shift: u32| { let (x, y) = ((a >> shift) & 0xFF, (b >> shift) & 0xFF); ((x * (255 - k) + y * k) / 255) << shift };
    channel(16) | channel(8) | channel(0)
}

/// The pattern's darkest and lightest colours at `contrast` (0 to 100; 20, the default, gives DARK and LIGHT).
pub fn colours(contrast: u8) -> (u32, u32) {
    let c = contrast.min(CONTRAST.1) as i32;
    let end = |sign: i32| (0..3).fold(0u32, |colour, i| {
        let shift = 16 - 8 * i as u32;
        colour | (((MID >> shift & 0xFF) as i32 + sign * REACH[i] * c / 100).clamp(0, 255) as u32) << shift
    });
    (end(-1), end(1))
}

/// The information's colours at brightness `info` (0 to 100): the text, the CPU graph's bars and the text's shadow.
pub fn ink(info: u8) -> (u32, u32, u32) {
    let k = info.min(INFO.1) as u32 * 255 / 100;
    let text = mix(MID, BRIGHT, k);
    (text, mix(MID, text, 160), mix(MID, SHADE, (k * 2).min(255)))
}

/// The information's edge, `thick` pixels wide, round its pixels in the rectangle (x, y, w, h) of `frame`: each CLEAR
/// pixel that far from one of them, across, down or aslant, takes `colour` (000-APP-0171).
pub fn outline(frame: &mut [u32], width: usize, height: usize, (x, y, w, h): (usize, usize, usize, usize), thick: usize, colour: u32) {
    let (x0, y0) = (x.saturating_sub(thick).min(width), y.saturating_sub(thick).min(height));
    let (x1, y1) = ((x + w + thick).min(width), (y + h + thick).min(height));
    let (cols, rows) = (x1 - x0, y1 - y0);
    if cols == 0 || rows == 0 { return; }
    let inked = |p: u32| p != CLEAR;
    // Across first: whether a row holds the information within `thick` of each pixel; then down those.
    let mut near = vec![false; cols * rows];
    for r in 0..rows {
        let row = &frame[(y0 + r) * width + x0..(y0 + r) * width + x1];
        for c in 0..cols { near[r * cols + c] = row[c.saturating_sub(thick)..(c + thick + 1).min(cols)].iter().any(|&p| inked(p)); }
    }
    for r in 0..rows {
        for c in 0..cols {
            let at = (y0 + r) * width + x0 + c;
            if frame[at] == CLEAR && (r.saturating_sub(thick)..(r + thick + 1).min(rows)).any(|rr| near[rr * cols + c]) { frame[at] = colour; }
        }
    }
}

// How a block is painted from the pattern's level there (0 to 255): the palette's colour, or the picture's pixels with
// their brightness times the gain, in 256ths (000-APP-0100).
enum Paint<'a> { Palette(&'a [u32]), Shade(&'a [u32], &'a [u32]) }

// A colour's channels times `gain` 256ths, each at most 255.
fn brighten(colour: u32, gain: u32) -> u32 {
    let channel = |shift: u32| ((colour >> shift & 0xFF) * gain >> 8).min(0xFF) << shift;
    channel(16) | channel(8) | channel(0)
}

/// The combined background's gain at each of the pattern's levels, in 256ths: from 100 - contrast percent of the
/// image's brightness at the darkest level to 100 + contrast at the lightest, the image as it is between them.
pub fn gains(contrast: u8) -> Vec<u32> {
    let c = contrast.min(CONTRAST.1) as i32;
    (0..256).map(|k: i32| (256 + (2 * k - 255) * c * 256 / (255 * 100)) as u32).collect()
}

// Each 2 × 2 block of the frame painted from the level `level` gives at its top-left pixel.
fn fill(frame: &mut [u32], width: usize, height: usize, paint: &Paint, level: impl Fn(usize, usize) -> usize) {
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let level = level(x, y).min(255);
            let (left, right) = (x, (x + 2).min(width));
            match *paint {
                Paint::Palette(palette) => {
                    let colour = palette[level];
                    for row in y..(y + 2).min(height) { for pixel in frame[row * width + left..row * width + right].iter_mut() { *pixel = colour; } }
                }
                Paint::Shade(base, gains) => {
                    let gain = gains[level];
                    for row in y..(y + 2).min(height) { for i in row * width + left..row * width + right { frame[i] = brighten(base[i], gain); } }
                }
            }
        }
    }
}

/// Frame `phase` of the pattern `config` chooses into `frame` (`width` × `height` pixels, row after row), between its
/// contrast's colours. The phase counts eighths of a table step: 16 a second at speed 1.
pub fn pattern(frame: &mut [u32], width: usize, height: usize, config: &Config, phase: u32) {
    if config.contrast == 0 { frame.fill(MID); return; }
    let (dark, light) = colours(config.contrast);
    let palette: Vec<u32> = (0..256).map(|k| mix(dark, light, k)).collect();
    draw(frame, width, height, config, phase, &Paint::Palette(&palette));
}

/// The picture `base` (as large as `frame`) into `frame`, made lighter where frame `phase` of the pattern is light and
/// darker where it is dark, as far as `gains` of the contrast says (000-APP-0100).
pub fn combined(frame: &mut [u32], base: &[u32], width: usize, height: usize, config: &Config, phase: u32) {
    if base.len() < width * height || frame.len() < width * height { return; }
    draw(frame, width, height, config, phase, &Paint::Shade(base, &gains(config.contrast)));
}

// Frame `phase` of the pattern, each block painted from its level as `paint` says.
fn draw(frame: &mut [u32], width: usize, height: usize, config: &Config, phase: u32, paint: &Paint) {
    if width == 0 || height == 0 { return; }
    let k = config.complexity.clamp(COMPLEXITY.0, COMPLEXITY.1) as usize;
    let p = phase as usize;
    let (w, h) = (width as i64, height as i64);
    // Where a point on a slow path is: the table at `a` across `span` around `middle`.
    let swing = |middle: i64, span: i64, a: usize| middle + span * at(a) as i64 / 127;
    match config.pattern {
        // Four sines crossing at slants; complexity 2 puts one period across the screen.
        Pattern::Waves => fill(frame, width, height, paint, |x, y| {
            let (u, v) = (x * PERIOD * k / (2 * width), y * PERIOD * k / (2 * height));
            let sum = at((v * 2 + PERIOD * 4).wrapping_sub(p / 16)) + at(u + p / 8) + at(u + v + p / 12) + at((u * 3 / 2 + PERIOD * 4 - v).wrapping_sub(p / 24));
            ((sum + 508) * 255 / 1016) as usize
        }),
        // Ripples spreading from centres that drift on slow ellipses: (complexity + 3) / 2 of them, complexity + 1
        // rings across the screen's height.
        Pattern::Rings => {
            let n = (k + 3) / 2;
            let centres: Vec<(i64, i64)> = (0..n).map(|i| {
                let a = p / 64 * (i + 1) + i * PERIOD / n;
                (swing(w / 2, w * 3 / 8, a), swing(h / 2, h * 3 / 8, a * 2 / 3 + PERIOD / 4))
            }).collect();
            let rings = ((k + 1) * PERIOD) as u64;
            fill(frame, width, height, paint, |x, y| {
                let sum: i32 = centres.iter().map(|&(cx, cy)| {
                    let (dx, dy) = (x as i64 - cx, y as i64 - cy);
                    let d = ((dx * dx + dy * dy) as u64).isqrt() * rings / height as u64;
                    at((d as usize).wrapping_sub(p / 8))
                }).sum();
                ((sum + 127 * n as i32) * 255 / (254 * n as i32)) as usize
            })
        }
        // Curtains of light hanging from the top, bending and swaying, some brighter than others, fading downwards;
        // complexity + 1 of them across the screen.
        Pattern::Aurora => fill(frame, width, height, paint, |x, y| {
            let (u, v) = (x * PERIOD * (k + 1) / width, y * PERIOD / (2 * height));
            let s = (u as i32 + at(v * 2 + u / 4 + p / 24) * 3 / 4 + PERIOD as i32) as usize;
            let ray = (at(s + p / 8) + at(s * 3 + p / 6) / 3).max(0) as usize; // 0..=169
            let glow = (191 + at(u / 3 + PERIOD - p / 32 % PERIOD)) as usize; // 64..=318
            let fade = 48 + (height - y) * (height - y) * 207 / (height * height);
            32 + ray * glow / 169 * fade / 255 * 223 / 318
        }),
        // Soft blobs of light drifting on crossing paths: complexity + 2 of them, smaller the more there are.
        Pattern::Blobs => {
            let n = k + 2;
            let r = (h / (k as i64 + 3)).max(1);
            let blobs: Vec<(i64, i64)> = (0..n).map(|i| {
                let a = p / 48 * (i % 3 + 1) + i * PERIOD * 2 / 7;
                let b = p / 64 * (i % 2 + 2) + i * PERIOD / 3 + PERIOD / 4;
                (swing(w / 2, w / 2 - r / 2, a), swing(h / 2, h / 2 - r / 2, b))
            }).collect();
            let r2 = (r * r) as u64;
            fill(frame, width, height, paint, |x, y| {
                let field: u64 = blobs.iter().map(|&(bx, by)| { let (dx, dy) = (x as i64 - bx, y as i64 - by); r2 * 256 / ((dx * dx + dy * dy) as u64 + r2) }).sum();
                field as usize
            })
        }
    }
}

/// The largest picture's side `cover` takes.
pub const LIMIT: usize = 8192;

// A picture scaled to cover a frame (cut at its longer sides, its middle kept), its rows taken in order as a decoder
// gives them: shrinking averages the pixels each frame pixel covers, growing repeats them.
struct Cover<'a> { frame: &'a mut [u32], width: usize, height: usize, num: usize, den: usize, ox: usize, oy: usize, sums: Vec<[u32; 4]>, row: Option<usize>, next: usize }

impl<'a> Cover<'a> {
    fn new(frame: &'a mut [u32], width: usize, height: usize, (iw, ih): (usize, usize)) -> Result<Self, &'static str> {
        if iw == 0 || ih == 0 || iw > LIMIT || ih > LIMIT { return Err("a picture of no size, or larger than 8192 pixels a side"); }
        // Frame pixels per picture pixel: num / den, the larger of the two ratios, so the picture covers the frame.
        let (num, den) = if width * ih >= height * iw { (width, iw) } else { (height, ih) };
        let (ox, oy) = ((iw * num / den).saturating_sub(width) / 2, (ih * num / den).saturating_sub(height) / 2);
        Ok(Self { frame, width, height, num, den, ox, oy, sums: vec![[0; 4]; if num < den { width } else { 0 }], row: None, next: 0 })
    }

    fn take(&mut self, iy: usize, pixels: &[u32]) {
        let (width, num, den) = (self.width, self.num, self.den);
        if pixels.is_empty() { return; }
        if num >= den {
            while self.next < self.height && (self.next + self.oy) * den / num <= iy {
                let line = &mut self.frame[self.next * width..self.next * width + width];
                for (x, p) in line.iter_mut().enumerate() { *p = pixels[((x + self.ox) * den / num).min(pixels.len() - 1)]; }
                self.next += 1;
            }
            return;
        }
        let fy = (iy * num / den).checked_sub(self.oy).filter(|&f| f < self.height);
        if fy != self.row { self.flush(); self.row = fy; }
        if fy.is_none() { return; }
        for (ix, &p) in pixels.iter().enumerate() {
            let Some(fx) = (ix * num / den).checked_sub(self.ox).filter(|&f| f < width) else { continue };
            let s = &mut self.sums[fx];
            s[0] += p >> 16 & 0xFF; s[1] += p >> 8 & 0xFF; s[2] += p & 0xFF; s[3] += 1;
        }
    }

    // The frame's row being summed, averaged into the frame.
    fn flush(&mut self) {
        let Some(fy) = self.row.take() else { return };
        for (fx, s) in self.sums.iter_mut().enumerate() {
            if s[3] > 0 { self.frame[fy * self.width + fx] = (s[0] / s[3]) << 16 | (s[1] / s[3]) << 8 | s[2] / s[3]; }
            *s = [0; 4];
        }
    }
}

/// The picture in `data` (a BMP, a PNG, a GIF, a WebP or a JPEG, told by its first bytes) scaled to cover `frame` of
/// `width` × `height` pixels, transparency over DARK; why not when it cannot be read.
pub fn cover(data: &[u8], frame: &mut [u32], width: usize, height: usize) -> Result<(), &'static str> {
    if width == 0 || height == 0 || frame.len() < width * height { return Err("no frame to cover"); }
    let size = if data.starts_with(b"BM") { bmp::size(data) } else if data.starts_with(b"\x89PNG") { png::size(data) } else if data.starts_with(b"GIF8") { gif::size(data) } else if data.starts_with(b"RIFF") { webp::size(data) } else if data.starts_with(&[0xFF, 0xD8]) { jpegdec::size(data) } else { return Err("not a BMP, PNG, GIF, WebP or JPEG") };
    let mut cover = Cover::new(frame, width, height, size.ok_or("a picture cut short")?)?;
    let mut take = |y: usize, row: &[u32]| cover.take(y, row);
    match data[0] {
        b'B' => { bmp::decode(data, LIMIT, &mut take)?; }
        0x89 => { png::decode(data, DARK, LIMIT, &mut take)?; }
        b'G' => { gif::decode(data, DARK, LIMIT, &mut take)?; }
        b'R' => { webp::decode(data, DARK, LIMIT, &mut take)?; }
        _ => match jpegdec::decode(data, LIMIT, &mut take) {
            Err(jpegdec::PROGRESSIVE) => { jpegdec::progressive(data, LIMIT, &mut take)?; }
            decoded => { decoded?; }
        },
    }
    cover.flush();
    Ok(())
}

/// What is drawn over the picture: the seconds since midnight, the date (year, month, day), the CPU load of the last
/// samples (percent, oldest first), the free memory in bytes (000-APP-0064) of `total` (000-APP-0069: the memory
/// gauge), the battery (211-APP-0070), a line about the network and its last rates (frames received and sent a second,
/// in thousandths, oldest first: 000-APP-0049's graph).
#[derive(Clone, Copy, Default)]
pub struct Info<'a> { pub seconds: Option<usize>, pub date: Option<(u32, u32, u32)>, pub cpu: &'a [u8], pub free: Option<u64>, pub total: Option<u64>, pub battery: Option<Power>, pub net: Option<&'a str>, pub traffic: &'a [(u64, u64)] }

/// The battery as its service last read it (idl/battery.wit, 211-APP-0070): on the mains, charging, the charge in
/// percent, and the minutes to empty and to full (`NO_MINUTES`: not discharging, or not charging).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Power { pub on_ac: bool, pub charging: bool, pub percent: u8, pub to_empty: u16, pub to_full: u16 }

/// battery.wit's minutes when there are none.
pub const NO_MINUTES: u16 = 0xFFFF;

impl Power {
    /// The minutes that matter now: to empty on the battery, to full while charging; None when the battery gives none.
    pub fn minutes(&self) -> Option<u16> {
        let m = if self.on_ac { if self.charging { self.to_full } else { NO_MINUTES } } else { self.to_empty };
        (m != NO_MINUTES).then_some(m)
    }
    /// Low: on the battery with less than 10 % left.
    pub fn low(&self) -> bool { !self.on_ac && self.percent < 10 }
}

/// Minutes as `2:41`, or `-:--` for none.
pub fn hours(minutes: Option<u16>) -> String { minutes.map_or(String::from("-:--"), |m| format!("{}:{:02}", m / 60, m % 60)) }

/// The battery's line on the background: `BAT 87% 2:41 LEFT`, `BAT 87% ⚡ 0:45 TO FULL`, `BAT 100% ⚡`, or
/// `NO BATTERY` (no service, or none fitted); at most `BATTERY` glyphs.
pub fn battery_line(power: Option<&Power>) -> String {
    match power {
        None => String::from("NO BATTERY"),
        Some(p) => match (p.on_ac, p.minutes()) {
            (false, Some(m)) => format!("BAT {}% {} LEFT", p.percent, hours(Some(m))),
            (false, None) => format!("BAT {}%", p.percent),
            (true, Some(m)) => format!("BAT {}% ⚡ {} TO FULL", p.percent, hours(Some(m))),
            (true, None) => format!("BAT {}% ⚡", p.percent),
        },
    }
}

// The lines' widths in glyphs: the date, the memory's line at most, the network's; the CPU graph's width and height in
// the other lines' glyph pixels (24 glyphs by 3 rows of them, as the time with seconds was wide at the first sizes).
const DATE: usize = 10;
const MEMORY: usize = 18;
const BATTERY: usize = 24;
const NET: usize = 24;
const GRAPH: usize = 24;
const GRAPH_ROWS: usize = 24;

// The time's width in glyphs: `HH:MM:SS`, or `HH:MM` without the seconds (000-APP-0068).
fn time_chars(config: &Config) -> usize { if config.seconds { 8 } else { 5 } }

/// The memory's line: `MEM 336 MiB FREE`, in GiB with a tenth from 10 GiB on; at most `MEMORY` glyphs.
pub fn memory_line(free: Option<u64>) -> String {
    match free {
        Some(bytes) if bytes >= 10 << 30 => format!("MEM {}.{} GiB FREE", bytes >> 30, (bytes % (1 << 30)) * 10 >> 30),
        Some(bytes) => format!("MEM {} MiB FREE", bytes >> 20),
        None => String::from("MEM - FREE"),
    }
}

/// A glyph of the 8 × 16 font: its rows, the leftmost pixel in the top bit.
pub type Glyph<'a> = &'a dyn Fn(char) -> [u8; 16];

/// The samples the CPU and NET graphs show: one a second, a minute.
pub const CPU_SAMPLES: usize = 60;

// `text` at (x, y) in the 8 × 16 font, each pixel `scale` × `scale`, over its shadow when it has one.
#[allow(clippy::too_many_arguments)]
fn text(frame: &mut [u32], width: usize, height: usize, x: usize, y: usize, text: &str, scale: usize, (colour, shadow): (u32, Option<u32>), glyph: Glyph) {
    for (shift, colour) in [shadow.map(|s| (scale.div_ceil(2), s)), Some((0, colour))].into_iter().flatten() {
        for (index, ch) in text.chars().enumerate() {
            let rows = glyph(ch);
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..8 {
                    if bits & (0x80 >> col) == 0 { continue; }
                    let (px, py) = (x + shift + (index * 8 + col) * scale, y + shift + row * scale);
                    for dy in 0..scale { for dx in 0..scale { if px + dx < width && py + dy < height { frame[(py + dy) * width + px + dx] = colour; } } }
                }
            }
        }
    }
}

/// Where the information goes on a frame of `width` × `height` pixels, each `unit` screen pixels wide, at wm's scale
/// `zoom` (percent, 000-APP-0061): its rectangle (x, y, w, h), and the scales of the time's and the other lines'
/// glyphs, at the sizes `config` gives them (000-APP-0068). None when it shows nothing.
pub fn layout(config: &Config, width: usize, height: usize, unit: usize, zoom: usize) -> Option<((usize, usize, usize, usize), usize, usize)> {
    if config.picture == Picture::None || !(config.time || config.date || config.cpu || config.memory || config.battery || config.net) { return None; }
    let unit = unit.max(1);
    let z = |pixels: usize| pixels * zoom.max(100) / 100 / unit;
    let sized = |pixels: usize, size: u16| sized(pixels, size, zoom, unit);
    let (big, small, gap) = (sized(6, config.time_size), sized(2, config.text_size), z(8));
    if config.face == Face::Analog {
        let mut w = 0;
        let mut h = 0;
        let mut add = |line_w: usize, line_h: usize| { w = w.max(line_w); h += if h > 0 { gap } else { 0 } + line_h; };
        // The dial (its radius in place of the time's glyph scale), the date, the gauges in a row, the network.
        let (radius, gauge) = (sized(DIAL, config.time_size), sized(GAUGE, config.text_size));
        let gauges = config.cpu as usize + config.memory as usize + config.battery as usize;
        if config.time { add(2 * radius, 2 * radius); }
        if config.date { add(DATE * 8 * small, 16 * small); }
        if gauges > 0 { add(gauges * gauge_cell(gauge, small) + (gauges - 1) * 2 * gap, gauge + gap / 2 + 16 * small); }
        if config.net { add(NET * 8 * small, 16 * small); }
        return place(config, width, height, z(32), (w, h)).map(|at| (at, radius, small));
    }
    // Keep the requested sizes on roomy screens. Fit whole glyph pixels inside the same margins on rotation.
    let margin = z(32);
    let space = (width.saturating_sub(2 * margin), height.saturating_sub(2 * margin));
    for small in (1..=small).rev() {
        let (mut w, mut h) = (0, 0);
        let mut add = |cols: usize, rows: usize| {
            w = w.max(cols * 8 * small);
            h += if h > 0 { gap } else { 0 } + rows;
        };
        if config.date { add(DATE, 16 * small); }
        if config.cpu { add(GRAPH, 16 * small + gap / 2 + GRAPH_ROWS * small); }
        if config.memory { add(MEMORY, 16 * small); }
        if config.battery { add(BATTERY, 16 * small); }
        if config.net { add(NET, 16 * small + gap / 2 + traffic_rows(small) + gap / 2 + 16 * small); }
        if w > space.0 || h > space.1 { continue; }
        let mut clock = big;
        if config.time {
            let cols = time_chars(config) * 8;
            if h > 0 { h += gap; }
            clock = clock.min(space.0 / cols).min(space.1.saturating_sub(h) / 16);
            if clock < big.min(small) { continue; }
            w = w.max(cols * clock);
            h += 16 * clock;
        }
        return place(config, width, height, margin, (w, h)).map(|at| (at, clock, small));
    }
    None
}

// `pixels` at the first size, at `size` percent and wm's scale `zoom`, in frame pixels of `unit` screen pixels.
fn sized(pixels: usize, size: u16, zoom: usize, unit: usize) -> usize { (pixels * size as usize * zoom.max(100) / 10_000 / unit.max(1)).max(1) }

/// `layout` within `area` (x, y, w, h) of the frame: the first screen of several (177-APP-0094).
pub fn layout_in(config: &Config, area: (usize, usize, usize, usize), unit: usize, zoom: usize) -> Option<((usize, usize, usize, usize), usize, usize)> {
    layout(config, area.2, area.3, unit, zoom).map(|((x, y, w, h), big, small)| ((area.0 + x, area.1 + y, w, h), big, small))
}

// The block of `w` × `h` at its place, `margin` from the edges (two cells: clear of the top bar and the status line).
fn place(config: &Config, width: usize, height: usize, margin: usize, (w, h): (usize, usize)) -> Option<(usize, usize, usize, usize)> {
    if w + 2 * margin > width || h + 2 * margin > height { return None; }
    let x = match config.place { Place::TopLeft | Place::BottomLeft => margin, Place::Center => (width - w) / 2, _ => width - margin - w };
    let y = match config.place { Place::TopLeft | Place::TopRight => margin, Place::Center => (height - h) / 2, _ => height - margin - h };
    Some((x, y, w, h))
}

// The NET graph's rows at the lines' glyph scale `small`: a half for each way and the middle line between them.
fn traffic_rows(small: usize) -> usize { GRAPH_ROWS * small / 2 * 2 + 1 }

// The analog face's sizes at the first size, in pixels: the dial's radius and a gauge's (000-APP-0069).
const DIAL: usize = 72;
const GAUGE: usize = 56;

// A gauge's column: its dial, or its label (`CPU 100%`) when that is wider.
fn gauge_cell(gauge: usize, small: usize) -> usize { (2 * gauge).max(8 * 8 * small) }

// A point of the frame, inside it.
fn plot(frame: &mut [u32], width: usize, height: usize, x: isize, y: isize, colour: u32) {
    if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height { frame[y as usize * width + x as usize] = colour; }
}

// A square of `size` pixels centred at (x, y).
fn dot(frame: &mut [u32], width: usize, height: usize, (x, y): (isize, isize), size: usize, colour: u32) {
    let (from, to) = (-(size as isize / 2), (size as isize + 1) / 2);
    for dy in from..to { for dx in from..to { plot(frame, width, height, x + dx, y + dy, colour); } }
}

// The point `radius` from (cx, cy) at `angle` steps of the sine table, 0 up and a quarter period to the right.
fn polar((cx, cy): (isize, isize), radius: usize, angle: usize) -> (isize, isize) {
    (cx + at(angle) as isize * radius as isize / 127, cy - at(angle + PERIOD / 4) as isize * radius as isize / 127)
}

// A line `size` pixels thick from `a` to `b`.
fn line(frame: &mut [u32], width: usize, height: usize, a: (isize, isize), b: (isize, isize), size: usize, colour: u32) {
    let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
    for i in 0..=steps { dot(frame, width, height, (a.0 + (b.0 - a.0) * i / steps, a.1 + (b.1 - a.1) * i / steps), size, colour); }
}

// An arc of `radius` round (cx, cy) from angle `from` for `span` steps of the sine table, `size` pixels thick.
#[allow(clippy::too_many_arguments)]
fn arc(frame: &mut [u32], width: usize, height: usize, centre: (isize, isize), radius: usize, (from, span): (usize, usize), size: usize, colour: u32) {
    let steps = (span * radius * 7 / PERIOD).max(8);
    for i in 0..=steps { dot(frame, width, height, polar(centre, radius, from + span * i / steps), size, colour); }
}

/// The memory in use, in percent of the frame pool, from the free bytes and the pool's (000-APP-0069).
pub fn used_percent(free: Option<u64>, total: Option<u64>) -> Option<u8> {
    match (free, total) { (Some(free), Some(total)) if total > 0 => Some(((total - free.min(total)) * 100 / total) as u8), _ => None }
}

// The analog face (000-APP-0069): a dial with twelve marks and the hands (the second's with `seconds`), the date, the
// gauges of the CPU load, the memory in use and the battery's charge (211-APP-0070; a half circle each, filled from the
// left, with a needle and a label), and the network's line, in one column from (x, y).
#[allow(clippy::too_many_arguments)]
fn analog(frame: &mut [u32], width: usize, height: usize, (x, mut y): (usize, usize), (radius, gauge, small, gap): (usize, usize, usize, usize), config: &Config, info: &Info, glyph: Glyph) {
    let (colour, dim, shadow) = ink(config.info);
    // The rim and the gauges' tracks, darker than what is lit on them.
    let track = mix(MID, colour, 80);
    let ink = (colour, shadowed(config, shadow));
    let stroke = |r: usize| (r / 24).max(1);
    if config.time {
        let centre = ((x + radius) as isize, (y + radius) as isize);
        let rim = radius.saturating_sub(stroke(radius));
        arc(frame, width, height, centre, rim, (0, PERIOD), stroke(radius), track);
        for hour in 0..12 {
            let angle = hour * PERIOD / 12;
            let inner = if hour % 3 == 0 { rim * 3 / 4 } else { rim * 7 / 8 };
            line(frame, width, height, polar(centre, inner, angle), polar(centre, rim, angle), stroke(radius) + (hour % 3 == 0) as usize, colour);
        }
        if let Some(s) = info.seconds {
            let (h, m, sec) = (s / 3600 % 12, s / 60 % 60, s % 60);
            let hour_angle = (h * 60 + m) * PERIOD / 720;
            line(frame, width, height, centre, polar(centre, rim / 2, hour_angle), stroke(radius) * 3, colour);
            line(frame, width, height, centre, polar(centre, rim * 4 / 5, (m * 60 + sec) * PERIOD / 3600), stroke(radius) * 2, colour);
            if config.seconds { line(frame, width, height, centre, polar(centre, rim * 9 / 10, sec * PERIOD / 60), stroke(radius), dim); }
        }
        dot(frame, width, height, centre, stroke(radius) * 4, colour);
        y += 2 * radius + gap;
    }
    if config.date {
        let line = match info.date { Some((year, month, day)) => format!("{:04}-{:02}-{:02}", year, month, day), None => String::from("----------") };
        text(frame, width, height, x, y, &line, small, ink, glyph);
        y += 16 * small + gap;
    }
    let cell = gauge_cell(gauge, small);
    // The battery's label: ⚡ on the mains.
    let bat = if info.battery.is_some_and(|p| p.on_ac) { "⚡" } else { "BAT" };
    let gauges: Vec<(&str, Option<u8>)> = [(config.cpu, "CPU", info.cpu.last().copied()), (config.memory, "MEM", used_percent(info.free, info.total)),
        (config.battery, bat, info.battery.map(|p| p.percent))].iter().filter(|g| g.0).map(|g| (g.1, g.2)).collect();
    for (i, (name, value)) in gauges.iter().enumerate() {
        let gx = x + i * (cell + 2 * gap);
        let centre = ((gx + cell / 2) as isize, (y + gauge) as isize);
        let size = (gauge / 10).max(2);
        // The half circle from the left (0 %) over the top to the right (100 %): three quarters of the period on.
        arc(frame, width, height, centre, gauge.saturating_sub(size), (3 * PERIOD / 4, PERIOD / 2), size, track);
        if let Some(p) = value {
            let span = PERIOD / 2 * (*p).min(100) as usize / 100;
            if span > 0 { arc(frame, width, height, centre, gauge.saturating_sub(size), (3 * PERIOD / 4, span), size, colour); }
            line(frame, width, height, centre, polar(centre, gauge * 4 / 5, 3 * PERIOD / 4 + span), (size / 2).max(1), colour);
        }
        let label = match value { Some(p) => format!("{:<3} {:3}%", name, p), None => format!("{:<3}    -", name) };
        text(frame, width, height, gx, y + gauge + gap / 2, &label, small, ink, glyph);
    }
    if !gauges.is_empty() { y += gauge + gap / 2 + 16 * small + gap; }
    if config.net {
        let line = info.net.unwrap_or("NET: NO COUNTERS");
        text(frame, width, height, x, y, line, small, ink, glyph);
    }
}

/// A card's traffic between two samples of its counters (frames sent, frames received, ms) as the background's line
/// (000-APP-0049): `NET IN 30/S OUT 12/S`, thousands as `K` from 10 000 a second. The nearest whole rate, and `<1` for
/// frames fewer than one in two seconds: a ping a second over samples a little more than a second apart made 0/S.
pub fn net_line(before: (u64, u64, u64), after: (u64, u64, u64)) -> String {
    let ms = after.2.saturating_sub(before.2).max(1);
    let rate = |was: u64, now: u64| {
        let frames = now.saturating_sub(was);
        let r = (frames.saturating_mul(1000) + ms / 2) / ms;
        if frames > 0 && r == 0 { String::from("<1") } else { whole(r) }
    };
    format!("NET IN {}/S OUT {}/S", rate(before.1, after.1), rate(before.0, after.0))
}

// A rate a second as the NET lines write it: thousands as `K` from 10 000.
fn whole(rate: u64) -> String { if rate >= 10_000 { format!("{}K", rate / 1000) } else { format!("{}", rate) } }

/// A card's rates between two samples of its counters (frames sent, frames received, ms), for the graph
/// (000-APP-0049): frames received and frames sent a second, in thousandths.
pub fn net_rates(before: (u64, u64, u64), after: (u64, u64, u64)) -> (u64, u64) {
    let ms = after.2.saturating_sub(before.2).max(1);
    let rate = |was: u64, now: u64| now.saturating_sub(was).saturating_mul(1_000_000) / ms;
    (rate(before.1, after.1), rate(before.0, after.0))
}

/// The NET graph's full height in frames a second: the largest of `rates` (in thousandths) rounded up to 1, 2 or 5
/// times a power of ten, 1 at least, so the graph keeps its scale while the traffic stays near it.
pub fn net_scale(rates: &[(u64, u64)]) -> u64 {
    let most = rates.iter().map(|&(received, sent)| received.max(sent)).max().unwrap_or(0).div_ceil(1000).max(1);
    let mut step = 1u64;
    while step <= most / 10 { step *= 10; }
    [1, 2, 5, 10].iter().map(|&k| step.saturating_mul(k)).find(|&top| top >= most).unwrap_or(u64::MAX)
}

/// The line under the NET graph: which way is which, its full height, and the time it spans.
pub fn net_scale_line(scale: u64) -> String { format!("↑IN ↓OUT 0–{}/S, 1 MIN", whole(scale)) }

/// The NET line's moves between still and traffic, for the log (000-APP-0049): the background's pixels are not text, and
/// a suite sees `ping` move the line.
#[derive(Default)]
pub struct NetMoves { still: Option<bool>, logged: usize }

impl NetMoves {
    /// How many moves the log takes, so a busy network does not fill it.
    pub const MOST: usize = 16;
    /// What `line`, a rate, says of the line: `MOVED` when traffic starts, `STILL` when it stops; None when it stays as
    /// it was, for the first rate, and past `MOST`.
    pub fn next(&mut self, line: &str) -> Option<&'static str> {
        let still = line == "NET IN 0/S OUT 0/S";
        let was = self.still.replace(still);
        if was.is_none_or(|was| was == still) || self.logged >= Self::MOST { return None; }
        self.logged += 1;
        Some(if still { "STILL" } else { "MOVED" })
    }
}

// The text's shadow: none over the aquarium, which shows through round the information's edge (000-APP-0171).
fn shadowed(config: &Config, shadow: u32) -> Option<u32> { (config.picture != Picture::Aquarium).then_some(shadow) }

/// Draws the information `config` asks for over `frame`, at its place: one column, each line from the block's left edge
/// (000-APP-0064). Over the aquarium, on CLEAR pixels, the shadow's colour is an edge round it instead, as wide as one of
/// the lines' glyph pixels: darker than the text, it keeps the glyphs' shapes, where a lighter one, filling the gaps
/// between their strokes, read 53 as 58 (000-APP-0171).
#[allow(clippy::too_many_arguments)]
pub fn overlay(frame: &mut [u32], width: usize, height: usize, unit: usize, zoom: usize, config: &Config, info: &Info, glyph: Glyph) {
    overlay_in(frame, width, height, (0, 0, width, height), unit, zoom, config, info, glyph)
}

/// `overlay` placed within `area` (x, y, w, h) of the frame (`layout_in`).
#[allow(clippy::too_many_arguments)]
pub fn overlay_in(frame: &mut [u32], width: usize, height: usize, area: (usize, usize, usize, usize), unit: usize, zoom: usize, config: &Config, info: &Info, glyph: Glyph) {
    let Some(((x, y, w, h), big, small)) = layout_in(config, area, unit, zoom) else { return };
    let z = |pixels: usize| pixels * zoom.max(100) / 100 / unit.max(1);
    let gap = z(8);
    if config.face == Face::Analog {
        let gauge = sized(GAUGE, config.text_size, zoom, unit);
        analog(frame, width, height, (x, y), (big, gauge, small, gap), config, info, glyph);
    } else {
        digital(frame, width, height, (x, y), (big, small, gap), config, info, glyph);
    }
    if config.picture == Picture::Aquarium { outline(frame, width, height, (x, y, w, h), small, ink(config.info).2); }
}

// The digital face: the time in large digits, then the date, the CPU load and its graph, the memory, the battery and
// the network with its graph, in one column from (x, y).
#[allow(clippy::too_many_arguments)]
fn digital(frame: &mut [u32], width: usize, height: usize, (x, mut y): (usize, usize), (big, small, gap): (usize, usize, usize), config: &Config, info: &Info, glyph: Glyph) {
    let (colour, graph, shadow) = ink(config.info);
    let ink = (colour, shadowed(config, shadow));
    if config.time {
        let line = match (info.seconds, config.seconds) {
            (Some(s), true) => format!("{:02}:{:02}:{:02}", s / 3600 % 24, s / 60 % 60, s % 60),
            (Some(s), false) => format!("{:02}:{:02}", s / 3600 % 24, s / 60 % 60),
            (None, seconds) => String::from(if seconds { "--:--:--" } else { "--:--" }),
        };
        // A glyph's ink starts in its second column: the large digits moved left by the difference, so their edge is the
        // smaller lines' edge.
        text(frame, width, height, x.saturating_sub(big.saturating_sub(small)), y, &line, big, ink, glyph);
        y += 16 * big + gap;
    }
    if config.date {
        let line = match info.date { Some((year, month, day)) => format!("{:04}-{:02}-{:02}", year, month, day), None => String::from("----------") };
        text(frame, width, height, x, y, &line, small, ink, glyph);
        y += 16 * small + gap;
    }
    if config.cpu {
        let graph_w = GRAPH * 8 * small;
        let label = match info.cpu.last() { Some(p) => format!("CPU {:3}%", p), None => String::from("CPU    -") };
        text(frame, width, height, x, y, &label, small, ink, glyph);
        y += 16 * small + gap / 2;
        let (gx, gh) = (x, GRAPH_ROWS * small);
        // A bar a sample, the newest at the right; a line along the bottom.
        let samples = &info.cpu[info.cpu.len().saturating_sub(CPU_SAMPLES)..];
        let bar = (graph_w / CPU_SAMPLES).max(1);
        for (i, &p) in samples.iter().enumerate() {
            let bx = gx + graph_w - (samples.len() - i) * bar;
            let bh = (p.min(100) as usize * gh).div_ceil(100);
            for py in y + gh - bh..y + gh { for px in bx..bx + bar { if px < width && py < height { frame[py * width + px] = graph; } } }
        }
        for px in gx..gx + graph_w { if px < width && y + gh < height { frame[(y + gh) * width + px] = colour; } }
        y += gh + gap;
    }
    if config.memory {
        text(frame, width, height, x, y, &memory_line(info.free), small, ink, glyph);
        y += 16 * small + gap;
    }
    if config.battery {
        text(frame, width, height, x, y, &battery_line(info.battery.as_ref()), small, ink, glyph);
        y += 16 * small + gap;
    }
    if config.net {
        let line = info.net.unwrap_or("NET: NO COUNTERS");
        text(frame, width, height, x, y, line, small, ink, glyph);
        y += 16 * small + gap / 2;
        // The last minute's traffic (000-APP-0049): a bar a sample, the frames received up from the middle line and the
        // frames sent down from it, the newest at the right; the line under it gives the full height.
        let (graph_w, half) = (GRAPH * 8 * small, traffic_rows(small) / 2);
        let samples = &info.traffic[info.traffic.len().saturating_sub(CPU_SAMPLES)..];
        let scale = net_scale(samples);
        let full = scale.saturating_mul(1000);
        let tall = |rate: u64| (rate.min(full) as u128 * half as u128).div_ceil(full as u128) as usize;
        let bar = (graph_w / CPU_SAMPLES).max(1);
        let middle = y + half;
        let mut paint = |rows: core::ops::Range<usize>, bx: usize| {
            for py in rows { for px in bx..bx + bar { if px < width && py < height { frame[py * width + px] = graph; } } }
        };
        for (i, &(received, sent)) in samples.iter().enumerate() {
            let bx = x + graph_w - (samples.len() - i) * bar;
            paint(middle - tall(received)..middle, bx);
            paint(middle + 1..middle + 1 + tall(sent), bx);
        }
        for px in x..x + graph_w { if px < width && middle < height { frame[middle * width + px] = colour; } }
        y += traffic_rows(small) + gap / 2;
        text(frame, width, height, x, y, &net_scale_line(scale), small, ink, glyph);
    }
}

/// The background's state in `wm`: its frame (the screen's pixels, or half of them each way when that would not fit
/// in 4 MiB), the picture scaled once, the pattern's phase, the CPU samples and the network's.
/// `zoom`: wm's scale in percent, which the information's glyphs and margins follow (000-APP-0061). The aquarium
/// (000-APP-0171): its scene on wm's cells, the seed a `random` one takes, the cells under the information, and
/// whether a scene started since it was last said.
pub struct Backdrop {
    pub config: Config, pub width: usize, pub height: usize, pub unit: usize, pub zoom: usize, pub frame: Vec<u32>, base: Option<Vec<u32>>, pub phase: u32, carry: usize,
    pub cpu: Vec<u8>, pub traffic: Vec<(u64, u64)>,
    pub scene: Option<Aquarium>, pub cells: Cells, pub seed: u32, spot: Option<(usize, usize, usize, usize)>, pub started: bool,
    /// Where the information goes, in screen pixels: the first screen of a desk of several (177-APP-0094); None, all of it.
    pub area: Option<(usize, usize, usize, usize)>,
    /// The clock (µs) the fish's decisions are timed by (000-APP-0174).
    pub clock: fn() -> u64,
}

/// wm's cells on the screen: where the first is, a cell's size in pixels, how many across and down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cells { pub origin: (usize, usize), pub size: (usize, usize), pub cols: usize, pub rows: usize }

impl Backdrop {
    /// For a screen of `screen` pixels; `image` reads the file `image <file>` names (None: the pattern is drawn instead,
    /// and the configuration keeps the image).
    pub fn new(config: Config, screen: (usize, usize), image: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> (Self, Option<String>) {
        let unit = if screen.0 * screen.1 * 4 <= 4 << 20 { 1 } else { 2 };
        let (width, height) = (screen.0 / unit, screen.1 / unit);
        let mut backdrop = Self { config: Config { picture: Picture::None, ..config.clone() }, width, height, unit, zoom: 100, frame: Vec::new(), base: None, phase: 0, carry: 0, cpu: Vec::new(),
                                  traffic: Vec::new(), scene: None, cells: Cells::default(), seed: 0, spot: None, started: false, area: None, clock: aquarium::still };
        let problem = backdrop.change(config, image);
        (backdrop, problem)
    }

    /// Another configuration: the picture read again only when it is another.
    pub fn change(&mut self, config: Config, image: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<String> {
        // An image that could not be read is tried again; the same image alone or under the pattern is kept.
        let same = match (config.picture.file(), self.config.picture.file()) {
            (Some(new), Some(old)) => new == old && self.base.is_some(),
            (None, None) => config.picture == self.config.picture,
            _ => false,
        };
        let settings = config.aquarium;
        self.config = config;
        if same {
            // The same reef with other settings; another motion or seed starts it again.
            if let Some(scene) = self.scene.as_mut() {
                let (motion, seed) = (scene.settings.motion, scene.seed);
                if !scene.configure(settings) { return Some(String::from("the aquarium's new reef did not fit in memory: the old one stays")); }
                self.started = (motion, seed) != (scene.settings.motion, scene.seed);
            }
            return None;
        }
        // The old picture goes before the new one is read; another background frees the reef.
        (self.frame, self.base, self.scene, self.spot) = (Vec::new(), None, None, None);
        let mut problem = None;
        if let Some(file) = self.config.picture.file() {
            let mut base = vec![DARK; self.width * self.height];
            match image(file).ok_or("not found, or larger than wm reads (32 MiB)").and_then(|data| cover(&data, &mut base, self.width, self.height)) {
                Ok(()) => self.base = Some(base),
                Err(why) => problem = Some(format!("{}: {}; the pattern instead", file, why)),
            }
        }
        if self.shown() { self.frame = vec![DARK; self.width * self.height]; }
        if self.config.picture == Picture::Aquarium { problem = self.start(); }
        problem
    }

    /// A turn changes the projection, so keep the running simulation and resize its grid at place().
    pub fn turn(&mut self, screen: (usize, usize), image: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Option<String> {
        let (mut fresh, problem) = Self::new(self.config.clone(), screen, image);
        fresh.clock = self.clock;
        fresh.seed = self.seed;
        fresh.cpu = core::mem::take(&mut self.cpu);
        fresh.traffic = core::mem::take(&mut self.traffic);
        fresh.scene = self.scene.take();
        *self = fresh;
        problem
    }

    /// wm's cells, at the start and when the scale changes: the reef drawn on them (000-APP-0171).
    pub fn place(&mut self, cells: Cells) -> Option<String> {
        self.cells = cells;
        if self.config.picture != Picture::Aquarium { return None; }
        if self.scene.as_mut().is_some_and(|scene| scene.resize(cells.cols, cells.rows)) { self.spot = None; return None; }
        self.start()
    }

    // The reef on wm's cells once they are known; None when it started or waits for them, else the still background
    // that stands in (its memory refused).
    fn start(&mut self) -> Option<String> {
        self.scene = None;
        self.spot = None;
        if self.cells.cols == 0 || self.cells.rows == 0 { return None; }
        let seed = self.config.aquarium.seed.unwrap_or(self.seed);
        self.scene = Aquarium::new(self.config.aquarium, seed, self.cells.cols, self.cells.rows);
        if let Some(scene) = self.scene.as_mut() { scene.clock = self.clock; }
        self.started = self.scene.is_some();
        if self.scene.is_some() { None } else { Some(format!("the aquarium needs more memory than wm may give it ({} MiB): a still background instead", aquarium::BUDGET >> 20)) }
    }

    /// The scene's cell (col, row) of wm's grid, drawn as a glyph; None: the frame's pixels there (no reef).
    pub fn cell(&self, col: usize, row: usize) -> Option<aquarium::Cell> { self.scene.as_ref()?.grid().cell(col, row).copied() }

    /// The information is drawn over the reef's cell (col, row): over its glyph go the pixels `blocks` gives there that are
    /// not CLEAR (000-APP-0171).
    pub fn over(&self, col: usize, row: usize) -> bool { self.spot.is_some_and(|(c0, r0, c1, r1)| (c0..c1).contains(&col) && (r0..r1).contains(&row)) }

    /// The desktop shows the background, not the `░` cells.
    pub fn shown(&self) -> bool { self.config.picture != Picture::None }

    /// A CPU sample (percent), kept for the graph.
    pub fn sample(&mut self, percent: u8) {
        if self.cpu.len() == CPU_SAMPLES { self.cpu.remove(0); }
        self.cpu.push(percent.min(100));
    }

    /// The network's rates (`net_rates`), kept for the NET graph over the last minute (000-APP-0049).
    pub fn traffic_sample(&mut self, rates: (u64, u64)) {
        if self.traffic.len() == CPU_SAMPLES { self.traffic.remove(0); }
        self.traffic.push(rates);
    }

    /// How often the pattern is drawn again (ms): `frame-ms` when set; else twice a second at speed 1, 20 times from
    /// speed 10.
    pub fn interval(&self) -> usize {
        if self.config.picture == Picture::Aquarium { return 1000 / self.config.aquarium.fps.clamp(aquarium::FPS.0, aquarium::FPS.1) as usize; }
        self.config.frame_ms.map_or_else(|| 500 / self.config.speed.clamp(1, 10) as usize, |ms| ms as usize)
    }

    /// A paused reef can still follow gravity, or have a last angle to ease back to the screen.
    pub fn ticking(&self) -> bool {
        self.moving() || self.scene.as_ref().is_some_and(|s| s.wants_tilt() || s.level.now != 0)
    }

    /// One visible frame interval. Only a changed picture asks the desktop to draw.
    pub fn tick(&mut self, ms: usize, read: impl FnOnce() -> Option<(aquarium::Reading, aquarium::Turn, u64)>) -> bool {
        let Some(scene) = self.scene.as_mut() else { self.advance(ms); return true };
        if scene.wants_tilt() {
            if let Some((reading, turn, age)) = read() { scene.sense_at(reading, turn, age); }
        }
        let before = scene.level.now;
        scene.advance(ms as u64);
        !scene.settings.paused || scene.level.now != before
    }

    /// The pattern `ms` milliseconds on: `speed` × 16 eighths of a table step a second.
    pub fn advance(&mut self, ms: usize) {
        if let Some(scene) = self.scene.as_mut() { scene.advance(ms as u64); return; }
        let total = self.carry + ms * self.config.speed.max(1) as usize * 16;
        self.phase = self.phase.wrapping_add((total / 1000) as u32);
        self.carry = total % 1000;
    }

    /// Draws the frame again: the pattern at its phase (or the picture, or both), the information over it.
    pub fn render(&mut self, info: &Info, glyph: Glyph) {
        if !self.shown() { return; }
        match &self.base {
            _ if self.config.picture == Picture::Aquarium => self.reef(),
            Some(base) if matches!(self.config.picture, Picture::Combined(_)) => combined(&mut self.frame, base, self.width, self.height, &self.config, self.phase),
            Some(base) => self.frame.copy_from_slice(base),
            None => pattern(&mut self.frame, self.width, self.height, &self.config, self.phase),
        }
        let info = Info { cpu: &self.cpu, traffic: &self.traffic, ..*info };
        let area = self.info_area();
        overlay_in(&mut self.frame, self.width, self.height, area, self.unit, self.zoom, &self.config, &info, glyph);
    }

    /// Where the information goes, in the frame's pixels (`area`).
    pub fn info_area(&self) -> (usize, usize, usize, usize) {
        let unit = self.unit.max(1);
        self.area.map_or((0, 0, self.width, self.height), |(x, y, w, h)| (x / unit, y / unit, (w / unit).min(self.width.saturating_sub(x / unit)), (h / unit).min(self.height.saturating_sub(y / unit))))
    }

    // The reef drawn again, and the frame's pixels over the cells the information and its edge touch made CLEAR, for
    // the information to be drawn on them: the reef shows through around it. Without a reef, the frame dark and still.
    fn reef(&mut self) {
        self.spot = None;
        let Cells { origin, size: (cw, ch), cols, rows } = self.cells;
        let unit = self.unit.max(1);
        let spot = layout_in(&self.config, self.info_area(), self.unit, self.zoom).filter(|_| cw > 0 && ch > 0).map(|((x, y, w, h), _, edge)| {
            let (x, y, right, bottom) = (x.saturating_sub(edge) * unit, y.saturating_sub(edge) * unit, (x + w + edge) * unit, (y + h + edge) * unit);
            (x.saturating_sub(origin.0) / cw, y.saturating_sub(origin.1) / ch, right.saturating_sub(origin.0).div_ceil(cw).min(cols), bottom.saturating_sub(origin.1).div_ceil(ch).min(rows))
        });
        let corner = self.corner(spot);
        let Some(scene) = self.scene.as_mut() else { self.frame.fill(DARK); return };
        scene.corner = corner;
        scene.render();
        let Some(spot) = spot else { return };
        let (x0, x1) = ((origin.0 + spot.0 * cw) / unit, (origin.0 + spot.2 * cw).div_ceil(unit).min(self.width));
        for fy in (origin.1 + spot.1 * ch) / unit..(origin.1 + spot.3 * ch).div_ceil(unit).min(self.height) {
            if x0 < x1 { self.frame[fy * self.width + x0..fy * self.width + x1].fill(CLEAR); }
        }
        self.spot = Some(spot);
    }

    // Where the aquarium counts the shrimp its tilt's fish or camera ate (100005-APP-0206): at the first screen's top
    // right, the row under the top bar and a column in from the edge, or under the information when it stands there.
    fn corner(&self, spot: Option<(usize, usize, usize, usize)>) -> Option<(usize, usize)> {
        let Cells { origin, size: (cw, ch), cols, rows } = self.cells;
        if cw == 0 || ch == 0 { return None; }
        let (x, y, w, _) = self.info_area();
        let unit = self.unit.max(1);
        let end = (((x + w) * unit).saturating_sub(origin.0) / cw).min(cols).checked_sub(1)?;
        let mut row = (y * unit).saturating_sub(origin.1).div_ceil(ch) + 1;
        if let Some((_, top, right, bottom)) = spot { if top <= row && row < bottom && right + 1 >= end { row = bottom; } }
        (row < rows).then_some((end, row))
    }

    /// The colour of the screen's pixel (x, y).
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        let (fx, fy) = (x / self.unit, y / self.unit);
        if fx < self.width && fy < self.height { self.frame.get(fy * self.width + fx).copied().unwrap_or(DARK) } else { DARK }
    }

    /// The screen's rectangle (x, y, width, height) as `fill(x, y, width, height, colour)` calls: one for each run of
    /// frame pixels of one colour in a band of rows, two divisions a band and none a pixel (000-APP-0091). It gives the
    /// pixels `pixel` gives.
    pub fn blocks(&self, x: usize, y: usize, width: usize, height: usize, fill: &mut dyn FnMut(usize, usize, usize, usize, u32)) {
        let unit = self.unit.max(1);
        let (right, bottom) = (x + width, y + height);
        let mut top = y;
        while top < bottom {
            let fy = top / unit;
            let below = ((fy + 1) * unit).min(bottom);
            let row = (fy < self.height).then(|| self.frame.get(fy * self.width..(fy + 1) * self.width)).flatten();
            let (mut fx, mut left) = (x / unit, x);
            let mut run: Option<(usize, u32)> = None; // where the run of one colour started, and its colour
            while left < right {
                let colour = row.and_then(|r| r.get(fx)).copied().unwrap_or(DARK);
                match run {
                    Some((_, c)) if c == colour => {}
                    Some((start, c)) => { fill(start, top, left - start, below - top, c); run = Some((left, colour)); }
                    None => run = Some((left, colour)),
                }
                left = ((fx + 1) * unit).min(right);
                fx += 1;
            }
            if let Some((start, c)) = run { fill(start, top, right - start, below - top, c); }
            top = below;
        }
    }

    /// The pattern moves (a picture alone does not): `abstract`, `combined`, or a picture that could not be read.
    pub fn moving(&self) -> bool {
        if self.config.picture == Picture::Aquarium { return self.scene.as_ref().is_some_and(|s| !s.settings.paused || s.turning()); }
        self.shown() && self.config.contrast != 0 && (self.base.is_none() || matches!(self.config.picture, Picture::Combined(_)))
    }
}
