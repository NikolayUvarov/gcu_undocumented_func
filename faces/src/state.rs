// faces' parts that need no system (205-APP-0195): its arguments, the view chosen, the state and its words on the wire,
// and the lines it says.
use alloc::format;
use alloc::string::String;

pub const USAGE: &str = "faces — one recorder-like state shown by two faces at once, as a port shows one state in a text menu and a window.\n\
Usage: faces [--view text|window|both|none] [--auto] [SECONDS]   (SECONDS 1 to 3600; without, until its faces close)\n\
faces holds the state: recording or stopped, and the frames counted while it records (10 a second). It starts each face\n\
as a program of its own, a client that asks for the state and changes it: the text face on its own screen (fg PID shows\n\
it; in a text window with --view both), the window face in a pixel window, which needs the window broker's client: start\n\
faces from the shell's window under wm. In a face R starts or stops the recording and Q closes that face. The view comes\n\
from --view, else from data/faces.conf (a line view = text|window|both|none), else it is text. --view none starts no\n\
face and says the state each second. faces ends when its faces have closed or after SECONDS; Esc or Ctrl+C ends it, and\n\
its faces then end too. --auto: each face changes the state once by itself (the text face after 2 s, the window face\n\
after 4 s), for a check.";

/// The setting a launch reads when no `--view` is given.
pub const CONF: &str = "data/faces.conf";

/// Which faces a launch shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View { Text, Window, Both, None }

impl View {
    pub fn parse(word: &str) -> Option<Self> {
        match word { "text" => Some(Self::Text), "window" => Some(Self::Window), "both" => Some(Self::Both), "none" => Some(Self::None), _ => None }
    }
    pub fn name(self) -> &'static str { match self { Self::Text => "TEXT", Self::Window => "WINDOW", Self::Both => "BOTH", Self::None => "NONE" } }
    pub fn text(self) -> bool { matches!(self, Self::Text | Self::Both) }
    pub fn window(self) -> bool { matches!(self, Self::Window | Self::Both) }
}

/// A face: a program of its own, known to the owner by the badge of the endpoint it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face { Text, Window }

impl Face {
    pub fn name(self) -> &'static str { match self { Self::Text => "TEXT", Self::Window => "WINDOW" } }
    pub fn arg(self) -> &'static str { match self { Self::Text => "text", Self::Window => "window" } }
    pub fn badge(self) -> u16 { match self { Self::Text => 1, Self::Window => 2 } }
    pub fn of_badge(badge: u16) -> Option<Self> { match badge { 1 => Some(Self::Text), 2 => Some(Self::Window), _ => None } }
    /// With --auto, when the face changes the state by itself (ms after its start).
    pub fn auto_ms(self) -> u64 { match self { Self::Text => 2000, Self::Window => 4000 } }
}

/// What a launch is: the owner of the state, or one of its faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role { Owner { view: Option<View>, seconds: Option<u32>, auto: bool }, Face { face: Face, auto: bool } }

/// The role from the whole argument text.
pub fn role(args: &str) -> Result<Role, &'static str> {
    let (mut view, mut seconds, mut auto, mut face) = (None, None, false, None);
    let mut words = args.split_whitespace();
    while let Some(word) = words.next() {
        match word {
            "--view" => view = Some(words.next().and_then(View::parse).ok_or("faces: --view takes text, window, both or none")?),
            "--face" => face = Some(match words.next() { Some("text") => Face::Text, Some("window") => Face::Window, _ => return Err("faces: --face takes text or window") }),
            "--auto" => auto = true,
            number => match number.parse::<u32>() {
                Ok(n) if (1..=3600).contains(&n) && seconds.is_none() => seconds = Some(n),
                _ => return Err("faces: the arguments are [--view text|window|both|none] [--auto] [SECONDS], SECONDS from 1 to 3600"),
            },
        }
    }
    match face {
        Some(face) if view.is_none() && seconds.is_none() => Ok(Role::Face { face, auto }),
        Some(_) => Err("faces: a face takes only --auto"),
        None => Ok(Role::Owner { view, seconds, auto }),
    }
}

/// The view `data/faces.conf` names: its `view = …` line, `#` starting a comment; None without one.
pub fn conf_view(text: &str) -> Result<Option<View>, String> {
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() { continue; }
        let Some((key, value)) = line.split_once('=') else { return Err(format!("{} line {}: not key = value", CONF, n + 1)) };
        if key.trim() != "view" { return Err(format!("{} line {}: {} is no setting of faces (view)", CONF, n + 1, key.trim())); }
        return View::parse(value.trim()).map(Some).ok_or_else(|| format!("{} line {}: view is text, window, both or none", CONF, n + 1));
    }
    Ok(None)
}

/// The view a launch shows and where it came from: the argument, else the setting, else the text face.
pub fn chosen(argument: Option<View>, setting: Option<View>) -> (View, &'static str) {
    match (argument, setting) {
        (Some(view), _) => (view, "FROM THE ARGUMENT"),
        (None, Some(view)) => (view, "FROM data/faces.conf"),
        (None, None) => (View::Text, "BY DEFAULT"),
    }
}

/// A face's calls: the state (with the revision the face shows), a change, its end.
pub const GET: usize = 1;
pub const TOGGLE: usize = 2;
pub const CLOSE: usize = 3;
/// Frames counted a second while it records.
pub const FRAMES_PER_S: u64 = 10;

/// The state both faces show. `revision` counts its changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State { pub revision: u32, pub recording: bool, pub frames: u64 }

impl State {
    /// The state in a reply's two words.
    pub fn words(self) -> [usize; 2] { [(self.revision as usize) << 1 | self.recording as usize, self.frames as usize] }
    pub fn from_words(words: [usize; 2]) -> Self { Self { revision: (words[0] >> 1) as u32, recording: words[0] & 1 == 1, frames: words[1] as u64 } }
    /// Started or stopped: a new revision, the frames counted so far kept.
    pub fn toggled(self) -> Self { Self { revision: self.revision + 1, recording: !self.recording, frames: self.frames } }
    pub fn line(self) -> String { format!("STATE {}: {}, FRAME {}", self.revision, if self.recording { "RECORDING" } else { "STOPPED" }, self.frames) }
}

/// The frames counted: those before the recording last started, and those since, at `FRAMES_PER_S`.
pub fn frames(before: u64, since_ms: Option<u64>) -> u64 { before + since_ms.map_or(0, |ms| ms * FRAMES_PER_S / 1000) }
