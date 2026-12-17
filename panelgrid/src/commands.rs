// panelgrid's command line (100005-APP-0213, for MOB's 100005-MOB-0078): one line of at most LINE_MAX printable ASCII
// bytes, a command and its options, each checked before anything changes. `--session N` names the session a command is
// for (refused when stale); `--seq N` numbers a delivery, and a repeated one gets the same answer without acting again.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The longest line taken.
pub const LINE_MAX: usize = 128;
/// The ranges a command's numbers are checked against: a grid's step in pixels, a checkerboard's pitch, a play's dwell
/// in ms and its passes.
pub const STEP: (u16, u16) = (2, 128);
pub const PITCH: (u16, u16) = (1, 64);
pub const INTERVAL_MS: (u32, u32) = (500, 60_000);
pub const PASSES: (u16, u16) = (1, 100);
/// The longest screen name (display.wit's string<16>).
pub const NAME_MAX: usize = 16;

/// The two phases of a pattern, drawn at the same coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { A, B }

/// What is shown: the numbered frames, a grid of lines `step` apart from `offset`, a lit field, or a checkerboard of
/// `pitch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern { Frames, Grid { step: u16, offset: u16 }, Light, Checks { pitch: u16, phase: Phase } }

/// What `next`, `prev` and `play` step through: 100005-MOB-0077's ten pages, each phase pair at the same pitch.
pub const SEQUENCE: [Pattern; 10] = [
    Pattern::Frames, Pattern::Grid { step: 16, offset: 0 }, Pattern::Grid { step: 8, offset: 4 }, Pattern::Light,
    Pattern::Checks { pitch: 24, phase: Phase::A }, Pattern::Checks { pitch: 24, phase: Phase::B },
    Pattern::Checks { pitch: 12, phase: Phase::A }, Pattern::Checks { pitch: 12, phase: Phase::B },
    Pattern::Checks { pitch: 6, phase: Phase::A }, Pattern::Checks { pitch: 6, phase: Phase::B },
];

impl Pattern {
    /// Its name as the answers and the picture give it.
    pub fn name(&self) -> String {
        match *self {
            Pattern::Frames => String::from("frames"),
            Pattern::Grid { step, offset } => format!("grid step {} offset {}", step, offset),
            Pattern::Light => String::from("light"),
            Pattern::Checks { pitch, phase } => format!("checks pitch {} phase {:?}", pitch, phase),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    List,
    Start { screen: String },
    Show(Pattern),
    Phase(Phase),
    Hold,
    Next,
    Prev,
    Play { interval_ms: u32, passes: u16 },
    Status,
    Stop,
}

/// A line read: its command, the session it names and its delivery's number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line { pub command: Command, pub session: Option<u32>, pub seq: Option<u32> }

// The value of option `name`, once at most.
fn option<'a>(options: &[(&'a str, &'a str)], name: &str) -> Result<Option<&'a str>, String> {
    let mut found = options.iter().filter(|(n, _)| *n == name);
    let first = found.next().map(|(_, v)| *v);
    if found.next().is_some() { return Err(format!("--{} given twice", name)); }
    Ok(first)
}

// A number within `range`.
fn number<T: core::str::FromStr + PartialOrd + core::fmt::Display + Copy>(name: &str, text: Option<&str>, range: (T, T)) -> Result<T, String> {
    let text = text.ok_or_else(|| format!("--{} is missing", name))?;
    let value: T = text.parse().map_err(|_| format!("--{} is not a number: {}", name, text))?;
    if value < range.0 || value > range.1 { return Err(format!("--{} {} is out of {}..{}", name, value, range.0, range.1)); }
    Ok(value)
}

fn phase(text: &str) -> Result<Phase, String> {
    match text { "A" | "a" => Ok(Phase::A), "B" | "b" => Ok(Phase::B), _ => Err(format!("no phase {}: A or B", text)) }
}

/// One line read and checked; why not, otherwise.
pub fn parse(line: &str) -> Result<Line, String> {
    if line.len() > LINE_MAX { return Err(format!("a line of {} bytes: at most {}", line.len(), LINE_MAX)); }
    if line.bytes().any(|b| !(0x20..0x7f).contains(&b)) { return Err(String::from("only printable ASCII")); }
    let mut words = line.split_ascii_whitespace();
    let verb = words.next().ok_or_else(|| String::from("an empty line"))?;
    let mut args: Vec<&str> = Vec::new();
    let mut options: Vec<(&str, &str)> = Vec::new();
    while let Some(word) = words.next() {
        match word.strip_prefix("--") {
            Some(name) => options.push((name, words.next().ok_or_else(|| format!("--{} has no value", name))?)),
            None => args.push(word),
        }
    }
    let session = option(&options, "session")?.map(|v| number("session", Some(v), (1u32, u32::MAX))).transpose()?;
    let seq = option(&options, "seq")?.map(|v| number("seq", Some(v), (1u32, u32::MAX))).transpose()?;
    let known: &[&str] = match (verb, args.first().copied()) {
        ("start", _) => &["screen"],
        ("show", Some("grid")) => &["step", "offset"],
        ("show", Some("checks")) => &["pitch", "phase"],
        ("play", _) => &["interval-ms", "passes"],
        _ => &[],
    };
    if let Some((name, _)) = options.iter().find(|(n, _)| *n != "session" && *n != "seq" && !known.contains(n)) { return Err(format!("{} takes no --{}", verb, name)); }
    let args_at_most = |n: usize| if args.len() > n { Err(format!("{} takes {} word{} after it", verb, n, if n == 1 { "" } else { "s" })) } else { Ok(()) };
    let command = match verb {
        "list" => { args_at_most(0)?; Command::List }
        "start" => {
            args_at_most(0)?;
            let screen = option(&options, "screen")?.ok_or_else(|| String::from("start needs --screen NAME"))?;
            if screen.len() > NAME_MAX || !screen.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) { return Err(format!("no screen is named {}", screen)); }
            Command::Start { screen: String::from(screen) }
        }
        "show" => {
            args_at_most(1)?;
            match args.first().copied() {
                Some("frames") => Command::Show(Pattern::Frames),
                Some("light") => Command::Show(Pattern::Light),
                Some("grid") => {
                    let step = number("step", option(&options, "step")?, STEP)?;
                    let offset = number("offset", option(&options, "offset")?.or(Some("0")), (0u16, step - 1))?;
                    Command::Show(Pattern::Grid { step, offset })
                }
                Some("checks") => {
                    let pitch = number("pitch", option(&options, "pitch")?, PITCH)?;
                    Command::Show(Pattern::Checks { pitch, phase: phase(option(&options, "phase")?.unwrap_or("A"))? })
                }
                Some(other) => return Err(format!("no pattern {}: frames, grid, light or checks", other)),
                None => return Err(String::from("show what: frames, grid, light or checks")),
            }
        }
        "phase" => { args_at_most(1)?; Command::Phase(phase(args.first().copied().ok_or_else(|| String::from("phase A or B"))?)?) }
        "hold" => { args_at_most(0)?; Command::Hold }
        "next" => { args_at_most(0)?; Command::Next }
        "prev" => { args_at_most(0)?; Command::Prev }
        "play" => {
            args_at_most(0)?;
            Command::Play { interval_ms: number("interval-ms", option(&options, "interval-ms")?, INTERVAL_MS)?, passes: number("passes", option(&options, "passes")?.or(Some("1")), PASSES)? }
        }
        "status" => { args_at_most(0)?; Command::Status }
        "stop" => { args_at_most(0)?; Command::Stop }
        other => return Err(format!("no command {}: list, start, show, phase, hold, next, prev, play, status, stop", other)),
    };
    Ok(Line { command, session, seq })
}

/// A screen the program may name: its name, native size in pixels, and whether a pixel window can be that large
/// (`mind::window::pixels_fit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen { pub name: String, pub width: u16, pub height: u16, pub fits: bool }

/// A play: its dwell, its passes over `SEQUENCE`, and the steps left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play { pub interval_ms: u32, pub passes: u16, pub left: u32 }

/// The bench's state: the screens, the session running (0: none), what it shows, and the last delivery's answer.
pub struct Bench {
    pub screens: Vec<Screen>,
    pub session: u32,
    pub screen: Option<usize>,
    pub pattern: Pattern,
    pub frame: u32,
    pub playing: Option<Play>,
    last: Option<(u32, u32, String)>,
    started: u32,
}

impl Bench {
    pub fn new(screens: Vec<Screen>) -> Self { Self { screens, session: 0, screen: None, pattern: Pattern::Frames, frame: 0, playing: None, last: None, started: 0 } }

    /// The session ends without a command (the grant ended, it was not given, the program idled): the line to report.
    pub fn end(&mut self, why: &str) -> String {
        let s = self.session;
        (self.session, self.screen, self.playing) = (0, None, None);
        format!("ENDED SESSION {}: {}", s, why)
    }

    /// One step of a play when its dwell is over: the new state, or None when it is done (it holds the last pattern).
    pub fn step(&mut self) -> Option<String> {
        let play = self.playing.as_mut()?;
        if play.left == 0 { self.playing = None; return None; }
        play.left -= 1;
        self.advance(1);
        Some(self.state())
    }

    // The next (or previous) pattern of `SEQUENCE`, as a new frame; from a pattern not in it, its first.
    fn advance(&mut self, by: isize) {
        let n = SEQUENCE.len() as isize;
        self.pattern = match SEQUENCE.iter().position(|p| *p == self.pattern) {
            Some(i) => SEQUENCE[((i as isize + by) % n + n) as usize % SEQUENCE.len()],
            None => SEQUENCE[0],
        };
        self.frame += 1;
    }

    /// The answer to one line: `OK …` or `REFUSED: why`, never more than one line. A delivery repeated with the same
    /// `--seq` in the same session gets the first answer again and changes nothing.
    pub fn answer(&mut self, text: &str) -> String {
        let line = match parse(text) { Ok(line) => line, Err(why) => return format!("REFUSED: {}", why) };
        if let (Some(seq), Some((session, last, answer))) = (line.seq, &self.last) {
            if *session == self.session && seq == *last { return answer.clone(); }
            if *session == self.session && seq < *last { return format!("REFUSED: --seq {} is older than {}", seq, last); }
        }
        let answer = match self.act(&line) { Ok(text) => format!("OK {}", text), Err(why) => format!("REFUSED: {}", why) };
        // A stale session's delivery numbers nothing of the session running.
        if let Some(seq) = line.seq.filter(|_| line.session.map_or(true, |s| s == self.session)) { self.last = Some((self.session, seq, answer.clone())); }
        answer
    }

    fn act(&mut self, line: &Line) -> Result<String, String> {
        let running = self.session != 0;
        match (line.session, &line.command) {
            (_, Command::List) | (None, Command::Start { .. }) => {}
            (Some(s), Command::Start { .. }) => return Err(format!("start makes a session; --session {} names one", s)),
            (Some(s), _) if s != self.session || !running => return Err(format!("session {} is not the one running ({})", s, self.session)),
            (_, _) if !running => return Err(String::from("no session: start --screen NAME first")),
            _ => {}
        }
        match &line.command {
            Command::List => Ok(self.screens.iter().map(|s| format!("{} {}x{}{}", s.name, s.width, s.height, if s.fits { "" } else { " (too large)" })).collect::<Vec<_>>().join(" ")),
            Command::Start { screen } => {
                if running { return Err(format!("session {} is running: stop it first", self.session)); }
                let index = self.screens.iter().position(|s| s.name == *screen).ok_or_else(|| format!("no screen is named {}", screen))?;
                let s = &self.screens[index];
                if !s.fits { return Err(format!("{}'s raster {}x{} is larger than a pixel window (at most 1920 x 1200 in all)", s.name, s.width, s.height)); }
                self.started += 1;
                (self.session, self.screen, self.pattern, self.frame, self.playing) = (self.started, Some(index), Pattern::Frames, 0, None);
                Ok(format!("SESSION {} SCREEN {}", self.session, screen))
            }
            Command::Show(pattern) => { self.pattern = *pattern; self.frame += 1; self.playing = None; Ok(self.state()) }
            Command::Phase(p) => match self.pattern {
                Pattern::Checks { pitch, .. } => { self.pattern = Pattern::Checks { pitch, phase: *p }; self.frame += 1; Ok(self.state()) }
                _ => Err(String::from("only checks have phases")),
            },
            Command::Hold => { self.playing = None; Ok(self.state()) }
            Command::Next => { self.advance(1); self.playing = None; Ok(self.state()) }
            Command::Prev => { self.advance(-1); self.playing = None; Ok(self.state()) }
            // Each pass shows every pattern of `SEQUENCE` once, from the one after this.
            Command::Play { interval_ms, passes } => {
                self.playing = Some(Play { interval_ms: *interval_ms, passes: *passes, left: *passes as u32 * SEQUENCE.len() as u32 });
                Ok(self.state())
            }
            Command::Status => Ok(self.state()),
            Command::Stop => { let s = self.session; (self.session, self.screen, self.playing) = (0, None, None); Ok(format!("SESSION {} STOPPED", s)) }
        }
    }

    /// The session, the frame and the pattern, as each answer reports them.
    pub fn state(&self) -> String {
        let play = self.playing.map_or(String::new(), |p| format!(" PLAY {} ms x {}, {} LEFT", p.interval_ms, p.passes, p.left));
        format!("SESSION {} FRAME {} {}{}", self.session, self.frame, self.pattern.name(), play)
    }
}
