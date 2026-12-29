//! A native ASCII aquarium as wm's background (000-APP-0171, docs/wm-aquarium-background.md): fish, an anemone, rocks,
//! corals and plankton in a three-dimensional reef, drawn as a grid of coloured glyphs of the 8 × 16 font. The camera
//! stays at the anemone (`aquarium`) or swims forward through a reef made segment by segment, stopping at each
//! anemone on its way (`travel`); it looks out of a fish's eyes (`fish-eye`) or shows the anemone, the journey and a
//! fish's first person in turn (`showcase`, 000-APP-0172). After ASCII Lab's clownfish (THIRD_PARTY.md). Fixed point and fixed steps of 50 ms:
//! the same seed and the same steps give the same scene, whenever the frames come. No system calls:
//! tests/aquarium_host.rs. The fish's intelligence is a setting of its own, off by default (brain.rs, 000-APP-0174).
pub mod apart;
pub mod brain;
pub mod draw;
mod optics;
pub use optics::Lens;
pub mod fish;
pub mod food;
pub mod math;
pub mod reef;
pub mod steering;
pub mod tilt;
pub mod world;

pub use brain::{Backend, Refusal};
pub use draw::{Cell, Grid, Palette, Tint};
pub use fish::Detail;
pub use tilt::{Horizon, Reading, Steering, Stick, Turn};
pub use world::{Follow, Motion, Phase, Showtimes, BLEND_S, PHASE_S, SHOWTIMES};

use alloc::boxed::Box;
use brain::{Brain, Steer};
use math::F;
use world::World;

pub const MOTIONS: [(&str, Motion); 4] = [("aquarium", Motion::Aquarium), ("travel", Motion::Travel), ("fish-eye", Motion::FishEye), ("showcase", Motion::Showcase)];
/// The ranges of the settings: the camera's speed (5 is the reef's own pace, 0 holds the camera), the fish (1 few,
/// 5 many), the brightness (percent) and the frames a second.
pub const SPEED: (u8, u8) = (0, 10);
pub const DENSITY: (u8, u8) = (1, 5);
pub const BRIGHTNESS: (u8, u8) = (10, 100);
pub const FPS: (u8, u8) = (5, 20);
/// The workload's (000-APP-0180): the most fish (`aquarium-fish-cap`; auto, the density's own number) and how many of
/// each hundred of the light's beams stand (`aquarium-beams`).
pub const FISH_CAP: (u8, u8) = (0, world::MAX_FISH as u8);
pub const BEAMS: (u8, u8) = (0, 100);

/// The aquarium's settings, as `data/wm.conf` keeps them. `seed` None: a new one at each start, logged. `follow` is
/// the fish `fish-eye` looks out of, `show` Showcase's times (000-APP-0172). `intelligence` the fish's steering model
/// on, apart from the camera's motion, `brain` where it runs, and while on each fish's decisions a second and the time
/// a step may give them, µs (000-APP-0174). `water` and `sand` their colours on, else black (000-APP-0175). `palette`
/// the light's look, `bright` unless the owner chose `soft` (000-APP-0181). The workload's (000-APP-0180), each apart
/// from the others and from the intelligence: `fish_cap` the most fish (None: the density's number), `beams` of each
/// hundred of the light's beams standing, each with its pool on the sand, and `detail` how finely the fish are drawn.
/// `steer` what the phone's tilt steers from, off by default (100005-APP-0206). `horizon` along the screen by default, or
/// level with the ground as the tilt says (100005-APP-0214).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings { pub motion: Motion, pub speed: u8, pub density: u8, pub brightness: u8, pub fps: u8, pub paused: bool, pub seed: Option<u32>, pub follow: Follow, pub show: Showtimes,
                      pub intelligence: bool, pub brain: Backend, pub brain_rate: u8, pub brain_budget: u16, pub water: bool, pub sand: bool,
                      pub palette: Palette, pub fish_cap: Option<u8>, pub beams: u8, pub detail: Detail, pub lens: Lens, pub steer: Steering, pub always_swim: bool, pub horizon: Horizon }

impl Default for Settings {
    fn default() -> Self { Self { motion: Motion::Aquarium, speed: 5, density: 3, brightness: 90, fps: 10, paused: false, seed: None, follow: Follow::Auto, show: SHOWTIMES, intelligence: false, brain: Backend::Cpu,
                                brain_rate: brain::RATE, brain_budget: brain::BUDGET_US, water: true, sand: true, palette: Palette::Bright, fish_cap: None, beams: BEAMS.1,
                                detail: Detail::Normal, lens: Lens::default(), steer: Steering::Off, always_swim: true, horizon: Horizon::Screen } }
}

/// Showcase's times within their bounds.
pub fn bounded(show: Showtimes) -> Showtimes {
    let phase = |s: u16| s.clamp(PHASE_S.0, PHASE_S.1);
    Showtimes { anemone: phase(show.anemone), travel: phase(show.travel), fish: phase(show.fish), blend: show.blend.clamp(BLEND_S.0, BLEND_S.1) }
}

/// The step every simulation takes.
pub const STEP_MS: u64 = 50;
/// The most steps one call catches up: after a longer wait the scene slows down instead of racing (`dropped_ms`).
pub const CATCH_UP: u64 = 8;
/// The memory the scene may hold, its grid included; wm's frame is apart.
pub const BUDGET: usize = 16 << 20;

/// The scene, its grid and its clock; the fish number `aquarium-follow` asked for that no fish has, and the changes of
/// the fish followed, of Showcase's phase and of the intelligence wm has logged. The fish's brain, its steering model
/// if one is in, and the clock that times its decisions (µs; `still`, none: only their count bounds a step). `drawn`:
/// the points and rays the last frame's fish took (000-APP-0180). The tilt's (100005-APP-0206): its last reading and
/// the desk's turn then, the ms since (None: no sensor has spoken), and where the shrimp eaten are counted on the
/// grid: the cell after the count's last and its row. The horizon's turn on the screen, and the grid a turned picture
/// is drawn on before the screen's cells are taken from it (100005-APP-0214; None until a turn needs it).
pub struct Aquarium { pub settings: Settings, pub seed: u32, world: World, grid: Grid, carry: u64, pub dropped_ms: u64, pub frames: u64, pub refused: Option<u32>, told: (u64, Option<(Phase, i64)>),
                      pub brain: Brain, model: Option<Box<dyn Steer>>, pub clock: fn() -> u64, told_mind: Option<(Mind, u8, u16)>, budget: usize, pub drawn: usize,
                      tilt: Option<(Reading, Turn, u64)>, pub corner: Option<(usize, usize)>, told_tilt: (TiltState, u64), pub level: tilt::Level, wide: Option<Grid> }

/// The tilt as wm says it (100005-APP-0206): not asked, asked with no sensor that spoke, steering, or level after a
/// second with no reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TiltState { Off, NoSensor, Steering, Quiet }

/// The intelligence as wm logs it: off, refused (why), or on with its backend.
pub type Mind = Option<Result<Backend, Refusal>>;

/// No clock: decisions are bounded by their count alone.
pub fn still() -> u64 { 0 }

impl Aquarium {
    /// The scene for `seed` on a grid of `cols` × `rows`; None when its memory is refused or beyond `BUDGET`.
    pub fn new(settings: Settings, seed: u32, cols: usize, rows: usize) -> Option<Self> { Self::within(settings, seed, cols, rows, BUDGET) }

    /// `new` within a budget of `budget` bytes.
    pub fn within(settings: Settings, seed: u32, cols: usize, rows: usize, budget: usize) -> Option<Self> {
        let world = World::new(seed as u64, settings.motion, settings.density, settings.speed)?;
        if world.bytes() > budget { return None; }
        let grid = Grid::new(cols, rows)?;
        let mut a = Aquarium { settings, seed, world, grid, carry: 0, dropped_ms: 0, frames: 0, refused: None, told: (0, None), brain: Brain::default(), model: None, clock: still,
                               told_mind: None, budget, drawn: 0, tilt: None, corner: None, told_tilt: (TiltState::Off, 0), level: tilt::Level::default(), wide: None };
        a.world.lens = settings.lens;
        a.world.always_swim = settings.always_swim;
        a.world.times = bounded(settings.show);
        a.world.set_cap(settings.fish_cap);
        a.refused = a.world.set_follow(settings.follow).err();
        if a.workspace() > budget { return None; }
        a.think_or_not();
        Some(a)
    }

    // The model in when the intelligence is on and its memory fits the budget, with the rate and time chosen
    // (000-APP-0174); off, the fish's ways forgotten and the rules steering them.
    fn think_or_not(&mut self) {
        self.brain.bound(self.settings.brain_rate, self.settings.brain_budget);
        if self.settings.intelligence && self.settings.brain.available() && self.model.is_none() {
            self.model = steering::Mlp::v1().filter(|m| self.workspace() + m.bytes() <= self.budget).map(|m| Box::new(m) as Box<dyn Steer>);
        }
        if !matches!(self.mind(), Some(Ok(_))) {
            self.brain.forget();
            for f in self.world.fish.iter_mut() { f.steer = None; }
        }
    }

    /// Another grid size (the screen, the font or wm's scale changed); false, the old one kept, when refused.
    pub fn resize(&mut self, cols: usize, rows: usize) -> bool {
        if (cols, rows) == (self.grid.cols, self.grid.rows) { return true; }
        self.wide = None;
        self.grid = Grid { cols: 0, rows: 0, cells: alloc::vec::Vec::new(), depth: alloc::vec::Vec::new(), owner: alloc::vec::Vec::new() };
        match Grid::new(cols, rows) { Some(g) => { self.grid = g; true } None => false }
    }

    /// Other settings: another seed, or `aquarium` or `travel` chosen, starts the reef again (false when its memory is
    /// refused, the old one kept); `fish-eye` and `showcase` keep the reef and its fish, the camera blending there
    /// (000-APP-0172). A fish number no fish has is kept in `refused`, the fish followed kept.
    pub fn configure(&mut self, settings: Settings) -> bool {
        let moved = settings.motion != self.settings.motion;
        if settings.seed.is_some_and(|s| s != self.seed) || (moved && !settings.motion.turns()) {
            let seed = settings.seed.unwrap_or(self.seed);
            let Some(world) = World::new(seed as u64, settings.motion, settings.density, settings.speed) else { return false };
            let caught = self.world.caught;
            (self.world, self.seed, self.told) = (world, seed, (0, None));
            self.world.caught = caught;
            self.brain.forget();
            self.world.times = bounded(settings.show);
            self.world.set_cap(settings.fish_cap);
            self.refused = self.world.set_follow(settings.follow).err();
        } else {
            self.world.times = bounded(settings.show);
            if settings.fish_cap != self.settings.fish_cap { self.world.set_cap(settings.fish_cap); }
            if settings.follow != self.settings.follow { self.refused = self.world.set_follow(settings.follow).err(); }
            if moved { self.world.set_motion(settings.motion); }
        }
        self.world.lens = settings.lens;
        (self.world.speed, self.world.density) = (settings.speed.min(SPEED.1), settings.density.clamp(DENSITY.0, DENSITY.1));
        // the shrimp counted again from none when the tilt steers again
        if settings.steer != Steering::Off && self.settings.steer == Steering::Off { self.world.caught = 0; }
        self.world.always_swim = settings.always_swim;
        self.settings = settings;
        self.world.steer(self.want());
        self.think_or_not();
        true
    }

    /// Another steering model in place of steering-v1 (000-APP-0174).
    pub fn load(&mut self, model: Box<dyn Steer>) { self.model = Some(model); }

    /// The intelligence: None off; refused, the rules steering, when its backend is not available or the model's
    /// memory was refused; else on, with its backend.
    pub fn mind(&self) -> Mind {
        if !self.settings.intelligence { return None; }
        let brain = self.settings.brain;
        Some(if !brain.available() { Err(Refusal::Backend(brain)) } else if self.model.is_none() { Err(Refusal::Memory) } else { Ok(brain) })
    }

    /// What wm logs once: the intelligence when it changed (at the start too), on with another rate or time as well.
    pub fn mind_news(&mut self) -> Option<Mind> {
        let mind = self.mind();
        let now = if matches!(mind, Some(Ok(_))) { (mind, self.brain.rate(), self.brain.budget_us()) } else { (mind, 0, 0) };
        (self.told_mind != Some(now)).then(|| { self.told_mind = Some(now); mind })
    }

    /// What wm logs once: the fish now followed (its number, design and length; None: none, the camera travels) when
    /// it changed, and Showcase's phase with its anemone when it changed.
    pub fn news(&mut self) -> (Option<Option<(u32, fish::Design, F)>>, Option<(Phase, i64)>) {
        let follow = (self.world.follows != self.told.0 && self.world.motion.turns()).then(|| self.world.followed());
        self.told.0 = self.world.follows;
        let phase = (self.world.motion == Motion::Showcase).then_some((self.world.phase, self.world.station)).filter(|&p| Some(p) != self.told.1);
        if phase.is_some() { self.told.1 = phase; }
        (follow, phase)
    }

    /// A reading of the phone's tilt as it comes, with the desk's turn (100005-APP-0206).
    pub fn sense(&mut self, reading: Reading, turn: Turn) {
        self.sense_at(reading, turn, 0);
    }

    /// A repeated IPC read cannot make an old sample fresh again.
    pub fn sense_at(&mut self, reading: Reading, turn: Turn, age_ms: u64) {
        self.tilt = Some((reading, turn, age_ms));
        self.world.steer(self.want());
    }

    // The stick the tilt asks for: none while off or before a sensor spoke, level a second after its last reading or
    // when it reads too weak to tell up from down.
    fn want(&self) -> Option<Stick> {
        let (reading, turn, since) = self.tilt?;
        if self.settings.steer == Steering::Off { return None; }
        if since > tilt::STALE_MS { return Some(Stick::default()); }
        Some(tilt::stick(self.settings.steer, reading, turn).unwrap_or_default())
    }

    pub fn tilt_state(&self) -> TiltState {
        match (self.settings.steer, self.tilt) {
            (Steering::Off, _) => TiltState::Off,
            (_, None) => TiltState::NoSensor,
            (_, Some((_, _, since))) if since > tilt::STALE_MS => TiltState::Quiet,
            _ => TiltState::Steering,
        }
    }

    // The horizon's turn the tilt asks for (100005-APP-0214): none along the screen or a second after the last reading;
    // the desk's turn as a wheel, or the last one asked while the face lies nearly flat.
    fn horizon_want(&self) -> F {
        match self.tilt {
            Some((reading, turn, since)) if self.settings.horizon == Horizon::Level && since <= tilt::STALE_MS => tilt::roll(reading, turn).unwrap_or(self.level.want),
            _ => 0,
        }
    }

    /// The horizon is turning on the screen still: the picture changes though the scene may be paused (100005-APP-0214).
    pub fn turning(&self) -> bool { self.level.now != self.level.want }

    /// The shrimp the tilt's fish or camera ate since it was last switched on.
    pub fn caught(&self) -> u64 { self.world.caught }

    /// A tilt sensor has spoken.
    pub fn sensed(&self) -> bool { self.tilt.is_some() }

    /// Whether `wm` should read the tilt sensor now: the horizon is level, paused or not and whatever the steering
    /// (100005-APP-0214), or the steering is on and the scene moves (100005-APP-0206).
    pub fn wants_tilt(&self) -> bool {
        self.settings.horizon == Horizon::Level || (self.settings.steer != Steering::Off && !self.settings.paused)
    }

    /// What wm logs once: the tilt's state when it changed, and the shrimp counted when they grew.
    pub fn tilt_news(&mut self) -> (Option<TiltState>, Option<u64>) {
        let (state, caught) = (self.tilt_state(), self.world.caught);
        let news = ((state != self.told_tilt.0).then_some(state), (caught > self.told_tilt.1).then_some(caught));
        self.told_tilt = (state, caught);
        news
    }

    /// `ms` milliseconds on, in whole steps of 50 ms, at most `CATCH_UP` of them; paused, none. The steps taken. The
    /// horizon eases towards the tilt's turn either way (100005-APP-0214).
    pub fn advance(&mut self, ms: u64) -> u64 {
        if let Some((_, _, since)) = self.tilt.as_mut() {
            *since = since.saturating_add(ms);
            let want = self.want();
            self.world.steer(want);
        }
        self.level.want = self.horizon_want();
        self.level.ease(ms);
        if self.settings.paused { self.carry = 0; return 0; }
        let total = self.carry + ms;
        let mut n = total / STEP_MS;
        self.carry = total % STEP_MS;
        if n > CATCH_UP { self.dropped_ms += (n - CATCH_UP) * STEP_MS; n = CATCH_UP; }
        let thinking = matches!(self.mind(), Some(Ok(_)));
        for _ in 0..n {
            if let (true, Some(model)) = (thinking, self.model.as_deref_mut()) {
                let clock = self.clock;
                self.brain.due(&self.world);
                self.brain.think(&mut self.world, model, &mut || clock());
            }
            self.world.step();
        }
        n
    }

    /// The grid drawn at the scene's present step: turned against the desk's turn while the horizon is level (100005-APP-0214).
    pub fn render(&mut self) -> &Grid {
        let s = self.settings;
        let (tint, beams) = (Tint { water: s.water, sand: s.sand, palette: s.palette }, s.beams.min(BEAMS.1));
        let turned = self.turned_grid().map(|g| (g, draw::turned_frame(self.grid.cols, self.grid.rows, self.level.now)));
        self.drawn = match turned {
            Some((mut wide, frame)) if frame.cols * frame.rows <= wide.cells.len() => {
                (wide.cols, wide.rows) = (frame.cols, frame.rows);
                let drawn = self.world.draw_in(&mut wide, frame, tint, beams, s.detail);
                draw::sample(&mut self.grid, &wide, &frame, self.level.now);
                self.wide = Some(wide);
                drawn
            }
            other => { self.wide = other.map(|(g, _)| g); self.world.draw(&mut self.grid, tint, beams, s.detail) }
        };
        let k = (self.settings.brightness.clamp(BRIGHTNESS.0, BRIGHTNESS.1) as F * math::ONE) / 100;
        if k < math::ONE { let (c, r) = (self.grid.cols, self.grid.rows); self.grid.dim(0..c, 0..r, k); }
        if let Some(corner) = self.corner.filter(|_| s.steer != Steering::Off && self.world.caught > 0) { self.count(corner); }
        self.frames += 1;
        &self.grid
    }

    // The shrimp eaten, a shrimp's glyphs and the number on a dark chip, ending before `corner`'s cell on its row.
    fn count(&mut self, (end, row): (usize, usize)) {
        let text = alloc::format!(" @))< {} ", self.world.caught);
        let (cols, n) = (self.grid.cols, text.len());
        if row >= self.grid.rows || end > cols || n > end { return; }
        for (k, ch) in text.bytes().enumerate() {
            let fg = if (1..5).contains(&k) { math::rgb(255, 146, 128) } else { math::rgb(240, 240, 232) };
            self.grid.cells[row * cols + end - n + k] = Cell { ch, fg, bg: math::rgb(10, 24, 36) };
        }
    }

    pub fn grid(&self) -> &Grid { &self.grid }

    // The grid a turned picture is drawn on, while the horizon is turned: made once for every turn of this screen, within
    // the budget; None at no turn or when its memory is refused (the picture then along the screen).
    fn turned_grid(&mut self) -> Option<Grid> {
        if self.level.now == 0 { return None; }
        if let Some(wide) = self.wide.take() { return Some(wide); }
        let most = draw::widest_frame(self.grid.cols, self.grid.rows);
        let need = most.cols * most.rows * (core::mem::size_of::<Cell>() + 5);
        if self.workspace() + need > self.budget { return None; }
        Grid::new(most.cols, most.rows).filter(|g| g.cells.len() >= most.cols * most.rows)
    }

    /// The bytes the scene holds, its grid and steering model included.
    pub fn workspace(&self) -> usize {
        core::mem::size_of::<Self>() + self.world.bytes() + self.grid.bytes() + self.model.as_ref().map_or(0, |m| m.bytes()) + self.wide.as_ref().map_or(0, |g| g.bytes())
    }

    pub fn check(&self) -> Result<(), &'static str> { self.world.check() }
    pub fn digest(&self) -> u64 { self.world.digest() }
    pub fn world(&self) -> &World { &self.world }
}
