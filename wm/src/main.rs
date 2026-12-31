#![no_std]
#![no_main]
// wm: the window manager (issue 088). It attaches to the window broker (157) with the manager client the shell lends
// it, shows every window on its own screen — text windows cell by cell, pixel windows over the cells — and passes the
// keys to the window in front. Programs it starts get a plain broker client, so they open a window instead of a
// screen, and only what wm holds and they ask for: the user's files, system information. The windows belong to the
// broker: when wm leaves (Alt+Q) or dies, the programs keep running and the next wm shows them where they were.
extern crate alloc;
mod meter;
mod touch_keys;
#[path = "../../common/poco_panel.rs"]
mod poco_panel;
mod panel_sleep;
use mind::{abi, input, tui};
use wm::desk;
#[path = "../../tools/jr510_uboot/phone_keys.rs"]
mod phone_keys;
#[path = "../../tools/jr510_uboot/phone_status.rs"]
mod phone_status;
#[path = "../../tools/panel_grid.rs"]
mod panel_grid;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use mind::abi::*;
use mind::gfx::Screen;
use mind::idl::{display, loader};
use mind::idl::window::{self as api, Placement};
use mind::input::Input;
use mind::ipc::{self, Endpoint, Message};
use mind::keys::Key;
use mind::mem::{Mapping, Pages};
use mind::tui::{Rect, Terminal, DARK};
use mind::window::{Grant, Kind, Surface, LAYOUT, STATE_CLOSE, TITLE};
use wm::background::{self, Backdrop, Cells, Config, Info, Power, CLEAR};
use wm::closing::{Closing, Turn};
use wm::damage::{Damage, Px};
use wm::desk::{is_unset, Action, Content, Mode, WholeNews, Win, Wm, BACKGROUND};
use wm::menu::{self, Kind as ProgramKind};
use wm::cellpaint::Pixels;
use wm::phases::{Drawn, Phase, Phases, Spans};

// REQUEST_GPIO: the pin controller's client where the board has one, passed on to pins and pinmap (issue u017).
// REQUEST_CAMERA: the video gateway's client, passed on to camera (158-APP-0043; the shell lends it without a question).
// REQUEST_SHELL: the shell's commands, for the menu's Shell item, the shell's own window (211-APP-0044).
// REQUEST_BATTERY: the battery service's client, for the top bar's item and the background's line, passed on (211-APP-0070).
// SLOT_WIFI: a copy of the shell's client of the Wi-Fi station (shell.wit 1.5), passed on to wifi from Settings (550-APP-0033).
// REQUEST_DISPLAY: the compositor's client, for the desk over every screen that wm draws and lends it (177-APP-0094).
// 128 MiB: the desktop background's frame and picture (000-APP-0047, 000-APP-0050), up to 4 MiB each, and a picture's
// file of up to 32 MiB as it is decoded, beside the rest; the desk of up to four screens (display.wit 1.7), 4 bytes a
// pixel: three 2560x1600 and one 1920x1080 hold 57 MiB.
mind::request!(REQUEST_WINDOW_MANAGER | REQUEST_FILES | REQUEST_SYSINFO | REQUEST_GPIO | REQUEST_CAMERA | REQUEST_SHELL | REQUEST_BATTERY | REQUEST_NET_COUNTERS | REQUEST_CLIPBOARD | REQUEST_DISPLAY, memory: 128);

const BROKER: Endpoint = Endpoint(SLOT_WINDOW);
const DISPLAY: Endpoint = Endpoint(SLOT_DISPLAY);
// How long wm waits for the compositor's desk calls; how often it reads the screens again; how long after the compositor
// refused the desk (wm not in front) it is offered again (177-APP-0094).
const DESK_MS: u32 = 1000;
const SCREENS_MS: usize = 2000;
const SCREENS_QUIET_MS: usize = 30_000;
const LEND_MS: usize = 250;
const RECEIVE: usize = 9; // leases, wake endpoints and the program client arrive here
const SCOPE: usize = 13; // a file client confined to one directory, for a program that asks for one file
const SYNC_MS: usize = 250;
// How long wm waits for the shell to answer its menu's Shell item; and to set the clock or the zone, which the shell may
// answer only after a command it runs or the cards' counters (a slow network stack) end.
const SHELL_MS: u32 = 2000;
// How long the network page waits for the station's country, in ms, and how often it reads it again while shown.
const STATION_MS: u32 = 500;
const COUNTRY_MS: usize = 2000;
const SETTING_MS: u32 = 8000;
// The time and the CPU load are drawn again each second (the pattern as often as its speed asks).
const INFO_MS: usize = 1000;
/// How long the shell may take to give the cards' counters, and how long it is not asked again after it did not: a
/// loaded machine's shell answers in more than 50 ms (gate 25, PCU), a busy one (a long command) not at all.
const NET_SHELL_MS: u32 = 250;
const SHELL_QUIET_MS: usize = 5_000;
// How often the battery is read: as often as its service reads it (idl/battery.wit).
const BATTERY_MS: usize = 5000;
// How often MIND Hub's requests that wait for the user are read again (100003-APP-0153).
const HUB_MS: usize = 5000;
// How long after the shell set the clock the background reads the RTC each second (000-APP-0055).
const FRESH_MS: usize = 120_000;

// A window wm shows: its lease of the surface, the program's wake endpoint, what was last drawn; the count of its
// asks for a whole screen and the version of the screens its header has, as wm last saw them (window.wit 2.1).
// `handed`: the count of changes whose frame was last handed on whole (window.wit 2.1): a frame is counted once.
struct Live { id: u32, _lease: Mapping, surface: Surface, waker: Option<usize>, changes: u32, asked: Option<(usize, usize)>, modifiers: u8, asks: u32, screens: u32, handed: u32, closing: Closing }

impl Live {
    fn wake(&self) { if let Some(waker) = self.waker { let _ = Endpoint(waker).send_timeout(&Message::new(0, 0), 2); } }
}

fn holds(slot: usize) -> bool { mind::dev::cap_info(slot).0 == CAP_KIND_ENDPOINT }

// A directory's entries for Settings' picture browser (000-APP-0072): names and whether each is a directory.
fn list_dir(dir: &str) -> Result<Vec<(String, bool)>, String> {
    let mut found = Vec::new();
    mind::fs::list(dir, |e| found.push((String::from(e.name_str()), e.is_dir))).map_err(|e| format!("{:?}", e))?;
    Ok(found)
}

// The POCO drops missed or stale readings. Other desktops keep the last on a missed poll (211-APP-0070).
fn battery(last: Option<Power>, phone: bool) -> Option<Power> {
    match mind::idl::battery::status(Endpoint(SLOT_BATTERY)) {
        Ok(Ok(s)) if phone && !phone_status::recent(s.percent, s.age_ms) => None,
        Ok(Ok(s)) => Some(Power { on_ac: s.on_ac, charging: s.charging, percent: s.percent.min(100), to_empty: s.to_empty, to_full: s.to_full }),
        Ok(Err(mind::idl::battery::Error::SampleOnly)) => {
            let s = mind::idl::battery::sample(Endpoint(SLOT_BATTERY)).ok()?.ok()?;
            Some(Power { on_ac: s.supply == mind::idl::battery::Supply::External,
                         charging: s.filling == mind::idl::battery::Filling::Yes,
                         percent: s.percent.min(100), to_empty: u16::MAX, to_full: u16::MAX })
        }
        Ok(Err(mind::idl::battery::Error::Unavailable)) if !phone => last,
        _ => None,
    }
}

// MIND Hub's requests that wait for the user, from data/improve/waiting: none when it is missing or not of its format.
fn hub_waiting() -> Vec<u64> {
    let Ok(file) = mind::fs::File::open(wm::waiting::FILE) else { return Vec::new() };
    let mut buffer = [0u8; wm::waiting::BYTES];
    let n = file.read_at(0, &mut buffer).unwrap_or(0);
    core::str::from_utf8(&buffer[..n]).ok().and_then(wm::waiting::read).map(|w| w.ids).unwrap_or_default()
}

// The lease of window `id`'s surface and its wake endpoint.
fn adopt(id: u32) -> Option<Live> {
    if !matches!(api::surface(BROKER, id, RECEIVE), Ok(Ok(()))) { return None; }
    let lease = Mapping::new(RECEIVE).ok();
    let _ = ipc::drop_cap(RECEIVE); // the mapping keeps the memory
    let lease = lease?;
    let surface = unsafe { Surface::new(lease.as_ptr::<u8>(), lease.len()) };
    Some(Live { id, _lease: lease, surface, waker: waker(id), changes: 0, asked: None, modifiers: 0, asks: 0, screens: 0, handed: 0, closing: Closing::No })
}

fn waker(id: u32) -> Option<usize> {
    if !matches!(api::waker(BROKER, id, RECEIVE), Ok(Ok(()))) { return None; }
    let copy = ipc::mint(RECEIVE, u8::MAX, 0, 0).ok();
    let _ = ipc::drop_cap(RECEIVE);
    copy
}

// A read-only lease of window `id`'s surface, for a program the user starts to record it (issue u014). It goes with
// the window: the broker revokes it when the window ends.
fn lease(id: u32) -> Option<usize> {
    if !matches!(api::surface(BROKER, id, RECEIVE), Ok(Ok(()))) { return None; }
    let copy = ipc::mint(RECEIVE, CAP_READ | CAP_GRANT, 0, 0).ok();
    let _ = ipc::drop_cap(RECEIVE);
    copy
}

fn title(surface: &Surface) -> String {
    let mut bytes = [0u8; TITLE];
    let len = surface.title(&mut bytes);
    String::from(core::str::from_utf8(&bytes[..len]).unwrap_or(""))
}

// The desktop menu's programs (issue u003): those on the boot disk that are not services, by what they ask for, as the
// loader's list says it (loader.wit 2.0). The loader reads the programs' files one after another from its start on, and
// the list is asked for again while some are not read; what it does not come to read is asked for by itself.
// `read`: every program is known.
struct Programs { unread: Vec<String>, found: Vec<(String, ProgramKind)>, since: usize, listed: Option<usize>, idle: u8, read: bool }

// The loader's time for more programs between two lists, and the lists without a new one after which wm asks by itself.
const LIST_MS: usize = 500;
const IDLE_LISTS: u8 = 6;

impl Programs {
    fn new() -> Self { Self { unread: Vec::new(), found: Vec::new(), since: mind::time::uptime_ms(), listed: None, idle: 0, read: false } }
    fn add(&mut self, name: String, requests: u32) {
        let kind = if requests & mind::process::REQUEST_WINDOW_MANAGER != 0 { ProgramKind::Manager }
                   else if requests & mind::process::REQUEST_CONSOLE != 0 { ProgramKind::Console } else { ProgramKind::Window };
        self.found.push((name, kind));
    }
    // One list, or one program's request read from its file; true when every program is known.
    fn step(&mut self) -> bool {
        if self.idle >= IDLE_LISTS {
            if let Some(name) = self.unread.pop() {
                if let Ok(Ok(requests)) = loader::inspect_requests(Endpoint::LOADER, &name) { self.add(name, requests); }
            }
            return self.unread.is_empty();
        }
        let now = mind::time::uptime_ms();
        if self.listed.is_some_and(|at| now - at < LIST_MS) { return false; }
        let had = self.found.len();
        self.found.clear();
        self.unread.clear();
        let listed = mind::process::each_program(Endpoint::LOADER, |p| match p.note {
            loader::Note::Read => self.add(String::from(p.name.as_str()), p.requests),
            loader::Note::Unread if !p.service => self.unread.push(String::from(p.name.as_str())),
            _ => {}
        });
        self.idle = if self.found.len() > had { 0 } else { self.idle + 1 };
        self.listed = Some(mind::time::uptime_ms());
        listed.is_ok() && self.unread.is_empty()
    }
}

// How long input must have been quiet before the catalogue's next read (205-APP-0193).
const CATALOGUE_QUIET_MS: usize = 500;

// A program wm started: what to tell the user, its process, the window lent to it to see (issue u014).
struct Started { message: String, pid: u64, window: Option<u32> }

// The Sound page's test tone after a change of the volume (000-APP-0076).
const TONE_HZ: usize = 880;
const TONE_MS: usize = 150;

// Starts `command` in a new window with a plain broker client and, of what it asks for, what wm holds. A program that
// asks for the display (`record -w`) sees window `front`, the one in front when the user started it.
fn launch(command: &str, front: Option<u32>) -> Result<Started, String> { start(command, front, false) }

// The network, which only the shell lends a program and wm cannot (shell.wit 1.14, 260-APP-0185, 950-APP-0186).
const SHELL_LENDS: u32 = mind::process::REQUEST_NETWORK | mind::process::REQUEST_TLS | mind::process::REQUEST_SSH;

// A program that asks for the network, or for Effector's bench lines (more::BENCH, 100005-APP-0213), starts in the
// shell's window, as typed there: what wm says of it; None to start it here, as before (no shell, a program that asks
// for neither, a shell that refuses this wm, or one wm starts itself). One that asks only for the bench lines starts
// here when the shell does not start it, without them.
fn through_shell(command: &str) -> Option<String> {
    if !holds(SLOT_SHELL) { return None; }
    // The menu's `console <program>` too: the shell's window is a console of its own.
    let command = command.strip_prefix("console ").map_or(command, str::trim);
    let name = command.split_whitespace().next().filter(|&name| !menu::starts_itself(name))?;
    let requests = loader::inspect_requests(Endpoint::LOADER, name).ok()?.ok()?;
    let bench = loader::inspect_more_requests(Endpoint::LOADER, name).ok().and_then(Result::ok).is_some_and(|more| mind::process::more::BENCH.in_word(more));
    if requests & SHELL_LENDS == 0 && !bench { return None; }
    let answer = mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::start_program(Endpoint(SLOT_SHELL), command));
    if requests & SHELL_LENDS == 0 && !matches!(answer, Ok(Ok(()))) {
        mind::println!("[WM] THROUGH THE SHELL: {name} not started there ({answer:?}): wm starts it, without Effector's bench lines");
        return None;
    }
    let text = match answer {
        Ok(Ok(())) if requests & SHELL_LENDS == 0 => format!("{name}: started in the shell's window, which lends it Effector's bench lines"),
        Ok(Ok(())) => format!("{name}: started in the shell's window, which lends it the network and what else it asks"),
        Ok(Err(mind::idl::shell::Error::Busy)) => format!("{name} not started: the shell's window runs a program (type {command} in another shell window)"),
        Ok(Err(mind::idl::shell::Error::Invalid)) => format!("{name} not started: the shell starts no program of that name"),
        Ok(Err(mind::idl::shell::Error::Refused)) => return None,
        Ok(Err(error)) => format!("{name} not started in the shell's window ({error:?}): type {command} in the shell"),
        Err(error) => shell_failed(&format!("{name} not started"), "start-program", "1.14", SETTING_MS, error),
    };
    mind::println!("[WM] THROUGH THE SHELL: {}", text);
    Some(text)
}

// `pass`: `console` is started for a console program that asks for the display; it gets the lease to pass on.
fn start(command: &str, front: Option<u32>, pass: bool) -> Result<Started, String> {
    let (name, args) = command.split_once(' ').map_or((command, ""), |(n, a)| (n, a.trim()));
    let failed = |error: loader::Error| format!("cannot start {}: {:?}", name, error);
    let lost = || format!("cannot start {}: the loader does not answer", name);
    let needs = loader::inspect(Endpoint::LOADER, name).map_err(|_| lost())?.map_err(failed)?;
    let requests = loader::inspect_requests(Endpoint::LOADER, name).map_err(|_| lost())?.map_err(failed)?;
    // A console program runs in a window of `console`, which shows what it prints (issue u004).
    let display = requests & mind::process::REQUEST_DISPLAY != 0;
    if needs.console || mind::process::console_run(requests, args) {
        return start(&format!("console {}", command), front.filter(|_| display), true)
            .map_err(|_| format!("{} is a console program, and there is no console to run it in: run it in the shell", name));
    }
    if requests & mind::process::REQUEST_WINDOW_MANAGER != 0 { return Err(format!("{} is a window manager", name)); }
    // One file: a client confined to its directory, or to the directory named (260-APP-0185), as the shell makes it,
    // from wm's own files client; a directory lent as itself reaches the program with `/` at its end, as from the shell.
    let mut marked = None;
    let lent_dir = (needs.file && !needs.files && holds(SLOT_FILE)).then(|| {
        let path = args.split_whitespace().next().unwrap_or("");
        let (volume, rest) = if path.is_empty() { ("ram", "") } else { mind::fs::split(path) };
        mind::fs::Dir::root(volume).and_then(|root| {
            let mut named = None;
            let dir = wm::scope::lent_dir(rest, |name| { named = root.dir(name, false).ok(); named.is_some() });
            marked = wm::scope::passed(args, rest, dir);
            match named { Some(named) => Ok(named), None => root.dir(dir, false) }
        }).ok()
    }).flatten();
    if !matches!(api::client(BROKER, RECEIVE), Ok(Ok(()))) { return Err(String::from("the window broker gives no client")); }
    let session = match loader::begin(Endpoint::LOADER, name, marked.as_deref().unwrap_or(args)) {
        Ok(Ok(session)) => session,
        Ok(Err(error)) => { let _ = ipc::drop_cap(RECEIVE); return Err(failed(error)); }
        Err(_) => { let _ = ipc::drop_cap(RECEIVE); return Err(lost()); }
    };
    let grant = |slot: usize, cap: usize| matches!(loader::grant(Endpoint::LOADER, session, slot as u8, cap), Ok(Ok(())));
    let window = grant(SLOT_WINDOW, RECEIVE);
    let _ = ipc::drop_cap(RECEIVE); // the loader holds its copy
    if !window { let _ = loader::abort(Endpoint::LOADER, session); return Err(format!("cannot start {}: no window client for it", name)); }
    let (mut lent, mut missing) = (Vec::from(["window"]), Vec::new());
    if needs.files {
        if holds(SLOT_FILE) && grant(SLOT_FILE, SLOT_FILE) { lent.push("files"); } else { missing.push("files"); }
    } else if needs.file {
        // The directory chosen above.
        let scoped = lent_dir.is_some_and(|dir| dir.scope(true, SCOPE).is_ok());
        if scoped && grant(SLOT_FILE, SCOPE) { lent.push("a directory"); } else { missing.push("the file's directory"); }
        if scoped { let _ = ipc::drop_cap(SCOPE); }
    }
    if requests & mind::process::REQUEST_AUTHORITY != 0 { missing.push("authority"); }
    else if needs.sysinfo { if holds(SLOT_SYSINFO) && grant(SLOT_SYSINFO, SLOT_SYSINFO) { lent.push("sysinfo"); } else { missing.push("sysinfo"); } }
    if needs.lifecycle { missing.push("lifecycle"); }
    if requests & mind::process::REQUEST_RECOVER != 0 { missing.push("recover"); } // the shell's alone, asked each time (308-APP-0122)
    if needs.log { missing.push("log"); }
    if requests & mind::process::REQUEST_NETWORK != 0 { missing.push("network"); }
    if requests & mind::process::REQUEST_TLS != 0 { missing.push("tls"); }
    if requests & mind::process::REQUEST_SSH != 0 { missing.push("ssh"); }
    if requests & mind::process::REQUEST_PARSE != 0 { missing.push("parse"); }
    if requests & mind::process::REQUEST_GPIO != 0 { if holds(SLOT_GPIO) && grant(SLOT_GPIO, SLOT_GPIO) { lent.push("gpio"); } else { missing.push("gpio"); } }
    if requests & mind::process::REQUEST_CAMERA != 0 { if holds(SLOT_CAMERA) && grant(SLOT_CAMERA, SLOT_CAMERA) { lent.push("camera"); } else { missing.push("camera"); } }
    if requests & mind::process::REQUEST_BATTERY != 0 { if holds(SLOT_BATTERY) && grant(SLOT_BATTERY, SLOT_BATTERY) { lent.push("battery"); } else { missing.push("battery"); } }
    if requests & mind::process::REQUEST_WIFI != 0 { if holds(SLOT_WIFI) && grant(SLOT_WIFI, SLOT_WIFI) { lent.push("wifi"); } else { missing.push("wifi"); } }
    if requests & mind::process::REQUEST_NET_COUNTERS != 0 { if holds(SLOT_NET) && grant(SLOT_NET, SLOT_NET) { lent.push("net-counters"); } else { missing.push("net-counters"); } }
    // The clipboard (000-APP-0032, clipboard.wit 1.1): a program's copy, which the service mints for wm's manager copy,
    // since a copy on the wire carries no right to badge. With none, the program keeps its own copy buffer.
    if requests & mind::process::REQUEST_CLIPBOARD != 0 && holds(SLOT_CLIPBOARD) {
        match mind::clipboard::program_client(Endpoint(SLOT_CLIPBOARD), RECEIVE) {
            Ok(()) => { if grant(SLOT_CLIPBOARD, RECEIVE) { lent.push("clipboard"); } else { missing.push("clipboard"); } let _ = ipc::drop_cap(RECEIVE); }
            Err(error) => { mind::println!("[WM] NO CLIPBOARD CLIENT FOR {}: {}", name, error.text()); missing.push("clipboard"); }
        }
    }
    // Not the screen: a read-only lease of the window in front, nothing else of it.
    let mut window = None;
    if let Some(id) = front.filter(|_| pass || display) {
        match lease(id) {
            Some(handle) => {
                if matches!(loader::grant_memory(Endpoint::LOADER, session, SLOT_DISPLAY as u8, handle), Ok(Ok(()))) { lent.push("a window to see"); window = Some(id); } else { missing.push("the display"); }
                let _ = ipc::drop_cap(handle); // the loader holds its copy
            }
            None => missing.push("the display"),
        }
    } else if display { missing.push("the display (no window in front)"); }
    // The shell's commands, for console to send the shell its own (211-APP-0044): the shell decides what it takes. Last:
    // a launch session holds 5 grants (requests-KRN.md), and the window to see matters more to a recorder.
    if requests & mind::process::REQUEST_SHELL != 0 { if holds(SLOT_SHELL) && grant(SLOT_SHELL, SLOT_SHELL) { lent.push("shell"); } else { missing.push("shell"); } }
    let pid = match loader::commit(Endpoint::LOADER, session) { Ok(Ok(pid)) => pid, Ok(Err(error)) => return Err(failed(error)), Err(_) => return Err(lost()) };
    mind::println!("[WM] STARTED {} PID {} WITH {}{}{}{}", name, pid, lent.join(","), if missing.is_empty() { "" } else { " WITHOUT " }, missing.join(","),
                   window.map_or(String::new(), |id| format!(" (WINDOW {} TO SEE)", id)));
    let message = format!("Started {} (PID {}) with {}{}", name, pid, lent.join(", "),
                          if missing.is_empty() { String::new() } else { format!("; without {}: wm does not hold it", missing.join(", ")) });
    Ok(Started { message, pid, window })
}

// How long `wm` shows that a window is recorded: the recording's -t (10 s by default) and 3 s more; less if the
// recorder ends first.
fn recording_ms(command: &str) -> usize {
    let mut words = command.split_whitespace();
    let mut seconds = 10;
    while let Some(word) = words.next() { if word == "-t" { seconds = words.next().and_then(|v| v.parse().ok()).unwrap_or(seconds); } }
    (seconds + 3) * 1000
}

// `recordings`: windows lent to a recorder — window, the recorder's process, until when (uptime ms). `screens`: the
// screens a program may name, the desk's generation and their version, written into each window's header (window.wit
// 2.1, 100005-KRN-0413). `unset`: new windows whose programs have not said their title yet, and since when. `leaving`: Alt+X
// waits for programs that ask first, so many of them (000-APP-0323).
struct Manager { wm: Wm, lives: Vec<Live>, generation: u64, saved: Vec<(u32, Rect, usize)>, recordings: Vec<(u32, u64, usize)>, screens: (Vec<mind::window::Screen>, u32, u32), unset: Vec<(u32, usize)>, leaving: Option<usize> }

// What the status line says of a window that is being closed.
fn closes(name: &str) -> String { format!("Closing \"{}\": its program is asked to end", name) }
fn asks(name: &str) -> String { format!("\"{}\" asks before it closes", name) }

impl Manager {
    fn live(&self, id: u32) -> Option<&Live> { self.lives.iter().find(|l| l.id == id) }

    // The desk's screens as wm laid them out, the first first, and the desk's generation: every header gets them anew.
    fn set_desk(&mut self, screens: Vec<mind::window::Screen>, generation: u32) {
        if screens == self.screens.0 && generation == self.screens.1 { return; }
        self.screens = (screens, generation, self.screens.2.wrapping_add(1).max(1));
    }

    // What wm answered a program's ask for a whole screen (100005-APP-0213), put in its header's copy of the grant, which
    // is all it is: wm decides from its own state.
    fn tell(&self, news: WholeNews) {
        let (id, grant) = match news {
            WholeNews::Granted { id, screen, .. } => (id, self.screens.0.get(screen).map(|s| Grant { screen, width: s.width as usize, height: s.height as usize, generation: self.screens.1 })),
            WholeNews::Refused { id } | WholeNews::Ended { id, .. } => (id, None),
        };
        if let Some(live) = self.live(id) { live.surface.set_grant(grant); live.wake(); }
    }

    // The raster of the screen whose whole a window has, in pixels.
    fn raster(&self, id: u32) -> Option<(usize, usize)> {
        let (_, screen) = self.wm.whole().filter(|w| w.0 == id)?;
        self.screens.0.get(screen).map(|s| (s.width as usize, s.height as usize))
    }

    // The windows the broker has now: new ones are adopted (at their saved place, or a new one), gone ones dropped.
    fn sync(&mut self) -> bool {
        let Ok(generation) = api::generation(BROKER) else { return false };
        // A program may lend its wake endpoint after wm saw its window.
        for live in self.lives.iter_mut().filter(|l| l.waker.is_none()) { live.waker = waker(live.id); }
        if generation == self.generation { return false; }
        self.generation = generation;
        let mut infos = Vec::new();
        let mut start = 0;
        while let Ok(Ok(list)) = api::list(BROKER, start) {
            infos.extend_from_slice(list.as_slice());
            if list.as_slice().len() < 16 { break; }
            start += 16;
        }
        let gone: Vec<u32> = self.lives.iter().map(|l| l.id).filter(|id| !infos.iter().any(|i| i.id == *id)).collect();
        for id in gone {
            mind::println!("[WM] GONE {}", id);
            self.unsay(id);
            self.wm.remove(id);
            self.lives.retain(|l| l.id != id);
        }
        infos.sort_by_key(|i| i.place.z);
        let known: Vec<u32> = self.lives.iter().map(|l| l.id).collect();
        for info in infos.iter().filter(|i| !known.contains(&i.id)) {
            // A window whose surface the broker cannot lend yet (its program is still setting it up) is tried again at
            // the next sync, whatever the generation says (211-APP-0044: the shell's window opened for a question).
            let Some(live) = adopt(info.id) else { self.generation = u64::MAX; continue };
            // A surface of another layout is not shown (window.wit 2.0, 205-KRN-0394).
            if let Some(layout) = live.surface.layout().filter(|&l| l != LAYOUT) {
                mind::println!("[WM] WINDOW {} REFUSED: ITS SURFACE HAS LAYOUT {}, WM READS LAYOUT {} (WINDOW.WIT 2.0: A PIXEL WINDOW'S POINTER IN PIXELS)", info.id, layout, LAYOUT);
                continue;
            }
            let content = if info.kind == api::Kind::Pixels { Content::Pixels } else { Content::Text };
            // The title is read first: with one comes the size the program opened with (000-KRN-0446).
            let (name, p) = (title(&live.surface), info.place);
            let size = live.surface.check().map_or((info.width as usize, info.height as usize), |(_, w, h)| (w, h));
            if p.columns == 0 {
                let now = mind::time::uptime_ms();
                let since = self.unset.iter().find(|u| u.0 == info.id).map_or(now, |u| u.1);
                if is_unset(&name, now - since) {
                    if since == now { self.unset.push((info.id, now)); }
                    if let Some(waker) = live.waker { let _ = ipc::drop_cap(waker); }
                    self.generation = u64::MAX;
                    continue;
                }
            }
            let mut win = Win::new(info.id, info.owner, content, size, &name);
            if p.columns > 0 && p.rows > 0 { win.rect = Rect::new(p.x as usize, p.y as usize, p.columns as usize, p.rows as usize); }
            self.wm.adopt(win);
            let r = self.wm.desk.get(info.id).map_or(Rect::default(), |w| w.rect);
            mind::println!("[WM] WINDOW {} PID {} {} {}X{} \"{}\" AT {},{} {}X{}", info.id, info.owner, if content == Content::Pixels { "PIXELS" } else { "TEXT" },
                           size.0, size.1, name, r.x, r.y, r.w, r.h);
            self.lives.push(live);
            self.leaving = None;
        }
        self.unset.retain(|u| infos.iter().any(|i| i.id == u.0) && !self.lives.iter().any(|l| l.id == u.0));
        true
    }

    // Titles, sizes and changes of the programs' surfaces; the sizes wm wants of the windows; places saved in the
    // broker; the windows being recorded. Returns (something to draw, pixel windows to draw again).
    fn follow(&mut self) -> (bool, Vec<u32>) {
        let mut dirty = false;
        let now = mind::time::uptime_ms();
        self.recordings.retain(|&(_, pid, until)| now < until && mind::process::alive(pid));
        for win in self.wm.desk.windows.iter_mut() {
            let recording = self.recordings.iter().any(|&(id, ..)| id == win.id);
            if win.recording != recording {
                mind::println!("[WM] {} {}", if recording { "RECORDING" } else { "RECORDED" }, win.id);
                win.recording = recording; dirty = true;
            }
        }
        let mut pixels = Vec::new();
        let (full, screen) = (self.wm.desk.full_screen(), Rect::new(0, 0, self.wm.desk.cols, self.wm.desk.rows));
        let whole = self.wm.whole().and_then(|(id, s)| self.screens.0.get(s).map(|s| (id, (s.width as usize, s.height as usize))));
        let mut asks = Vec::new();
        for live in self.lives.iter_mut() {
            // The screens a program may name, and its ask for one's whole raster (window.wit 2.1, 100005-KRN-0413).
            if live.screens != self.screens.2 { live.surface.set_screens(&self.screens.0, self.screens.1); live.screens = self.screens.2; }
            let (ask, count) = live.surface.whole_ask();
            if count != live.asks { live.asks = count; asks.push((live.id, ask)); }
            let changes = live.surface.changes();
            let Some(index) = self.wm.desk.index(live.id) else { continue };
            let win = &mut self.wm.desk.windows[index];
            if changes != live.changes {
                live.changes = changes; dirty = true;
                if win.content == Content::Pixels { pixels.push(live.id); }
            }
            if let Some((_, w, h)) = live.surface.check() {
                if win.size != (w, h) {
                    if win.content == Content::Pixels { mind::println!("[WM] PIXELS {} {}X{}", live.id, w, h); }
                    win.size = (w, h); dirty = true;
                }
            }
            let name = title(&live.surface);
            if !name.is_empty() && name != win.title {
                // A title written after wm adopted the window (the race of requests-APP, 2026-10-14) is logged once.
                if win.title.is_empty() { mind::println!("[WM] TITLE {} \"{}\"", live.id, name); }
                win.title = name; dirty = true;
            }
            // A window draws at the size of its frame's inside (issue u009), or of the screen when full (211-APP-0014), or
            // at its whole screen's raster (100005-APP-0213).
            let inner = if full == Some(live.id) { screen } else { win.rect.inner() };
            let wanted = match (whole.filter(|w| w.0 == live.id), win.content) {
                (Some((_, raster)), _) => raster,
                (None, Content::Text) => (inner.w, inner.h),
                (None, Content::Pixels) => (inner.w * 8, inner.h * 16),
            };
            if wanted != live.surface.size() && live.asked != Some(wanted) && inner.w > 0 && inner.h > 0 {
                live.surface.ask_size(wanted.0, wanted.1);
                live.asked = Some(wanted);
                live.wake();
            }
        }
        let area = self.wm.desk.area();
        for (z, w) in self.wm.desk.windows.iter().enumerate() {
            if self.saved.iter().any(|&(id, rect, at)| id == w.id && rect == w.rect && at == z) { continue; }
            let place = Placement { x: w.rect.x as u16, y: w.rect.y as u16, columns: w.rect.w as u16, rows: w.rect.h as u16, z: z as u16, minimized: false, maximized: w.rect == area };
            let _ = api::place(BROKER, w.id, &place);
            self.saved.retain(|&(id, ..)| id != w.id);
            self.saved.push((w.id, w.rect, z));
        }
        self.saved.retain(|&(id, ..)| self.lives.iter().any(|l| l.id == id));
        // An ask asks the user on that screen, or is granted at once to a program on the owner's list; its end, or 0, closes
        // the question or gives the screen back.
        for (id, ask) in asks {
            match ask {
                Some(screen) => {
                    let program = if self.wm.background.whole.is_empty() { None } else { self.wm.desk.get(id).and_then(|w| task_name(w.owner)) };
                    match self.wm.ask_whole(id, screen, program.as_deref()) {
                        Ok(false) => { mind::println!("[WM] WHOLE {} ASKED, SCREEN {}", id, screen); mind::println!("[WM] {}", self.wm.status()); }
                        Ok(true) => {}
                        Err(why) => mind::println!("[WM] WHOLE {} NOT ASKED: {}", id, why),
                    }
                }
                None => self.wm.drop_whole(id),
            }
            dirty = true;
        }
        // The keys for a field of the window in front (window.wit 2.1, 100005-KRN-0412).
        let front = self.wm.desk.focus().filter(|&id| self.live(id).is_some_and(|l| l.surface.wants_text()));
        if self.wm.text_wanted(front) {
            mind::println!("[WM] TEXT {}", front.map_or(String::from("WANTED BY NONE"), |id| format!("WANTED BY {}", id)));
            dirty = true;
        }
        (dirty, pixels)
    }

    // Shift, Ctrl and Alt as the window in front should see them: held as they are, and nothing held in the others
    // (a window that lost the focus in the middle of Alt+Tab must not keep Alt). Sent as modifier events.
    fn modifiers(&mut self, held: u8) {
        let focus = self.wm.desk.focus();
        let normal = matches!(self.wm.mode, Mode::Normal);
        for live in self.lives.iter_mut() {
            let wanted = if normal && Some(live.id) == focus { held } else { 0 };
            if live.modifiers == wanted { continue; }
            let word = input_event(0, KEY_ALT, wanted, wanted & MOD_ALT != 0, 0);
            if live.surface.push_event(word) { live.modifiers = wanted; live.wake(); }
        }
    }

    // Keys not for wm go to the window in front only.
    fn forward(&self, word: usize) {
        let Some(id) = self.wm.desk.focus() else { return };
        let Some(live) = self.live(id) else { return };
        if live.surface.push_event(word) { live.wake(); }
    }

    // A mouse event for window `id`'s program (issue u001), whether or not it is in front.
    fn pointer(&self, id: u32, word: usize) {
        let Some(live) = self.live(id) else { return };
        if live.surface.push_event(word) { live.wake(); }
    }

    fn close(&mut self, id: u32) {
        if let Some(live) = self.lives.iter_mut().find(|l| l.id == id) {
            live.closing = Closing::Told;
            live.surface.set_state(STATE_CLOSE);
            live.wake();
            mind::println!("[WM] CLOSE {}", id);
            self.wm.notice = Some(closes(&self.name(id)));
        }
    }
    fn name(&self, id: u32) -> String { self.wm.desk.get(id).map_or(String::new(), |w| w.title.clone()) }
    // The status line no longer says that window `id` is being closed.
    fn unsay(&mut self, id: u32) {
        let name = self.name(id);
        if self.wm.notice.as_ref().is_some_and(|said| *said == closes(&name) || *said == asks(&name)) { self.wm.notice = None; }
    }

    // What the programs answer to a close (000-APP-0323): the window of one that asks its user comes to the front. Returns
    // whether there is something to draw.
    fn answers(&mut self) -> bool {
        let (now, desk) = (mind::time::uptime_ms(), &self.wm.desk);
        let turns: Vec<(u32, Turn)> = self.lives.iter_mut().filter(|l| l.closing != Closing::No).filter_map(|l| {
            let runs = desk.get(l.id).is_some_and(|w| mind::process::alive(w.owner));
            l.closing.step(l.surface.state(), now, runs).map(|turn| (l.id, turn))
        }).collect();
        for &(id, turn) in &turns {
            mind::println!("[WM] {} {}", if turn == Turn::Asks { "ASKS" } else { "STAYS" }, id);
            self.unsay(id);
            // Whoever stays, the user stays with it.
            if turn == Turn::Stays { self.leaving = None; continue; }
            self.wm.desk.raise(id);
            self.wm.notice = Some(asks(&self.name(id)));
        }
        !turns.is_empty()
    }
    fn asking(&self) -> usize { self.lives.iter().filter(|l| l.closing == Closing::Asks).count() }

    // Alt+X: every program is asked to end. False: some ask their user first, and wm goes once they have ended, or when it is
    // pressed again; those still running then, or after 3 s, are named.
    fn close_all(&mut self) -> bool {
        if self.leaving.is_none() {
            let asked = api::close_all(BROKER).ok().and_then(Result::ok).unwrap_or(0);
            mind::println!("[WM] CLOSE ALL: {} WINDOWS", asked);
            for live in self.lives.iter_mut() { live.closing = Closing::Told; }
            let start = mind::time::uptime_ms();
            while mind::time::uptime_ms() - start < 3000 && self.lives.iter().any(|l| l.closing != Closing::Asks) { mind::time::sleep(100); self.sync(); self.answers(); }
            self.leaving = Some(0);
            if !self.leaves() { return false; }
        }
        for live in &self.lives { mind::println!("[WM] STILL RUNNING: WINDOW {} PID {}", live.id, self.wm.desk.get(live.id).map_or(0, |w| w.owner)); }
        true
    }
    // Whether no program asks any more after Alt+X; how many do is said each time it is another number.
    fn leaves(&mut self) -> bool {
        let (Some(said), asking) = (self.leaving, self.asking()) else { return false };
        if asking > 0 && asking != said {
            self.leaving = Some(asking);
            mind::println!("[WM] LEAVING: {} ASK", asking);
            self.wm.notice = Some(format!("{} before {} closed; Alt+X again leaves now and keeps {} hidden", if asking == 1 { String::from("A program asks") } else { format!("{} programs ask", asking) },
                                          if asking == 1 { "it is" } else { "they are" }, if asking == 1 { "it" } else { "them" }));
        }
        asking == 0
    }
}

// Copies a pixel window at 1:1 over all of its whole screen's raster `r` (100005-APP-0213), the cells' rounding left
// out: the content's top left at the raster's, black where the content is smaller.
fn blit_whole(screen: &Screen, r: Px, surface: &Surface) {
    let Some((Kind::Pixels, width, height)) = surface.check() else { return };
    let pixels = surface.content() as *const u32;
    let (x0, y0, w, h) = r;
    for y in 0..h {
        for x in 0..w {
            // Inside the size the header had when it was checked: within the surface's memory.
            let color = if x < width && y < height { unsafe { core::ptr::read_volatile(pixels.add(y * width + x)) } } else { 0 };
            screen.pixel(x0 + x, y0 + y, color);
        }
    }
}

// Screen `s`'s raster in the pixels wm draws: its place on a lent desk, else wm's own screen, the first alone.
fn raster_at(lent: Option<&Lent>, own: (usize, usize), s: usize) -> Option<Px> {
    match lent { Some(l) => l.screens.get(s).copied(), None => (s == 0).then_some((0, 0, own.0, own.1)) }
}

// A pointer event for window `id`'s program at cell (x, y) of its content: a pixel window gets the pixel of its content
// under the pointer (`pixel`, the desk's), a text window the cell (205-KRN-0394); a program with a whole screen the
// pixel of its raster at 1:1 (100005-APP-0213). Logged where `log`.
#[allow(clippy::too_many_arguments)]
fn to_program(manager: &Manager, lent: Option<&Lent>, own: (usize, usize), (px, py): (usize, usize), (x0, y0): (usize, usize), cell: (usize, usize),
              (id, x, y, buttons, wheel, across): (u32, usize, usize, u8, i32, i32), log: bool) {
    let pixels = manager.wm.desk.get(id).is_some_and(|w| w.content == Content::Pixels);
    let at = (px.saturating_sub(x0), py.saturating_sub(y0));
    let whole = manager.wm.whole().filter(|w| w.0 == id).and_then(|(_, s)| raster_at(lent, own, s));
    let (x, y) = match whole {
        Some((rx, ry, rw, rh)) => (px.clamp(rx, rx + rw.max(1) - 1) - rx, py.clamp(ry, ry + rh.max(1) - 1) - ry),
        None if pixels => wm::desk::content_pixel(at, cell, manager.wm.desk.content(id)),
        None => (x, y),
    };
    manager.pointer(id, mind::window::pointer_at(buttons, x, y, wheel, across));
    let pixel = if pixels { format!(" PIXEL, THE POINTER AT {},{} OF THE GRID", at.0, at.1) } else { String::new() };
    if log { mind::println!("[WM] POINTER {} AT {},{}{} BUTTONS={} WHEEL={} ACROSS={}", id, x, y, pixel, buttons, wheel, across); }
}

// The screens a program may name (window.wit 2.1), the first first: a lent desk's, else wm's own screen under the
// first's name; no rotation until display.wit says a screen's (100005-KRN-0385).
fn named_screens(lent: Option<&Lent>, seen: Option<&display::Desk>, own: (usize, usize)) -> Vec<mind::window::Screen> {
    match lent {
        Some(l) => l.names.iter().zip(&l.screens).map(|(name, &(_, _, w, h))| mind::window::Screen::new(name, w, h, 0)).collect(),
        None => {
            let name = seen.and_then(|d| d.screens.as_slice().iter().find(|s| s.first)).map_or("screen", |s| s.name.as_str());
            vec![mind::window::Screen::new(name, own.0, own.1, 0)]
        }
    }
}

// Copies the visible cells of pixel window `index` from its surface to the screen. The content has 8 × 16 pixels a
// cell; each cell of `cell` screen pixels shows its 8 × 16 stretched (wm's scale, 000-APP-0061).
#[allow(clippy::too_many_arguments)]
fn blit(screen: &Screen, origin: (usize, usize), cell: (usize, usize), owner: &[u16], cols: usize, index: usize, inner: Rect, surface: &Surface) {
    let Some((Kind::Pixels, width, height)) = surface.check() else { return };
    let pixels = surface.content() as *const u32;
    let tag = index as u16 + 1;
    let (cw, ch) = cell;
    for cy in inner.y..inner.bottom() {
        for cx in inner.x..inner.right() {
            if owner.get(cy * cols + cx) != Some(&tag) { continue; }
            let (sx, sy) = ((cx - inner.x) * 8, (cy - inner.y) * 16);
            for row in 0..ch {
                let y = sy + row * 16 / ch;
                for col in 0..cw {
                    let x = sx + col * 8 / cw;
                    // Inside the size the header had when it was checked: within the surface's memory.
                    let color = if x < width && y < height { unsafe { core::ptr::read_volatile(pixels.add(y * width + x)) } } else { 0 };
                    screen.pixel(origin.0 + cx * cw + col, origin.1 + cy * ch + row, color);
                }
            }
        }
    }
}

// The mouse pointer: an arrow, black outline (X) and white inside (W).

// A whole file of at most `limit` bytes from the user's files.
fn read_file(path: &str, limit: usize) -> Option<Vec<u8>> {
    let file = mind::fs::File::open(path).ok()?;
    if file.size() > limit { return None; }
    let mut data = vec![0u8; file.size()];
    (file.read_at(0, &mut data).ok()? == data.len()).then_some(data)
}

// The first screen's modes as the loader handed them over (handoff 46), and the one data/displays.txt asks for at the
// next start (000-APP-0111).
fn screen_modes(info: &BootInfo) -> wm::settings::ScreenModes {
    let count = (info.screen_mode_count as usize).min(info.screen_modes.len());
    let file = read_file("data/displays.txt", 64 << 10).unwrap_or_default();
    wm::settings::ScreenModes::new(&info.screen_modes[..count], (info.width, info.height), core::str::from_utf8(&file).unwrap_or(""))
}

// The desktop's background as data/wm.conf says (000-APP-0047): the default without the file; what is not understood
// is logged and left at the default.
fn backdrop(config: Config, screen: &Screen) -> (Backdrop, Option<String>) {
    let (mut backdrop, problem) = Backdrop::new(config, (screen.width, screen.height), &mut |file| read_file(file, 32 << 20));
    backdrop.clock = clock_us;
    (backdrop, problem)
}

// The monotonic clock in µs, which times the fish's decisions (000-APP-0174).
fn clock_us() -> u64 { mind::time::monotonic_ns() / 1000 }

// data/wm.conf, or the default without it; what is not understood is logged.
fn read_config_or(fallback: fn() -> Config) -> Config {
    match read_file(background::FILE, 64 << 10) {
        Some(data) => {
            let (config, problems) = Config::parse(&String::from_utf8_lossy(&data));
            for problem in &problems { mind::println!("[WM] {}: {}", background::FILE, problem); }
            config
        }
        None => fallback(),
    }
}

// Touch mode as `touch` decides it on a native panel of `native` pixels, logged (100005-APP-0197).
fn touch_line(config: &Config, native: (usize, usize)) -> bool {
    let on = wm::launcher::touch_on(config.touch, native);
    let how = wm::launcher::TOUCHES.iter().find(|t| t.1 == config.touch).map_or("auto", |t| t.0);
    mind::println!("[WM] TOUCH {} ({}, THE PANEL {}X{})", if on { "ON" } else { "OFF" }, how.to_uppercase(), native.0, native.1);
    on
}

// The background's configuration into data/wm.conf, for the next wm too (000-APP-0048).
fn save(config: &Config) -> bool {
    let text = config.format();
    mind::fs::File::create(background::FILE).and_then(|mut file| file.write_at(0, text.as_bytes())).is_ok_and(|n| n == text.len())
}

// Why a call of the shell's got no answer, after `what`: no answer in time (a command holds the shell), or a call the
// shell rejected as unknown, which a shell older than `since` (shell.wit) does, so wm and the shell are of two builds.
fn shell_failed(what: &str, call: &str, since: &str, waited_ms: u32, error: mind::sys::Error) -> String {
    match error {
        mind::sys::Error::Other(mind::abi::ERR_TIMEOUT) => format!("{}: the shell did not answer in {} s (a command running in its window?)", what, waited_ms / 1000),
        mind::sys::Error::Invalid => format!("{}: the shell does not know {}, so it is older than this wm (shell.wit {}): the two come from different builds", what, call, since),
        error => format!("{}: the shell does not answer ({:?})", what, error),
    }
}

// The CPUs' busy and idle time so far, summed (system information, as `load` reads it).
// Why the net line has no new frames: the shell is busy and no card client stands in (the line stays), or no source
// gives them.
enum NetMissing { Quiet, Why(&'static str) }

// The net line's sources, each with its last sample: the shell's, then the card client's.
const NET_SOURCES: [&str; 2] = ["EVERY CARD'S FRAMES", "THE CARD'S COUNTERS"];

// The frames sent and received and where they come from: every card the stack counts, the Wi-Fi station's too, from
// the shell (shell.wit 1.7, 000-APP-0096), else the card whose read-only client the shell lent (000-APP-0049). The card
// client stands in while the shell is busy, so the line moves while `ping` runs there. The cards counted, and how many
// of them are Wi-Fi stations, are for the log; `slow` when the shell was asked and did not answer in time.
fn net_frames(ask_shell: bool, slow: &mut bool) -> Result<(u64, u64, &'static str, Option<(usize, usize)>), NetMissing> {
    let (mut why, mut busy) = ("NET: NO COUNTERS", false);
    if holds(SLOT_SHELL) {
        busy = !ask_shell;
        if ask_shell {
            match mind::idl::wire::with_timeout(NET_SHELL_MS, || mind::idl::shell::net_counters(Endpoint(SLOT_SHELL))) {
                Ok(Ok(cards)) if cards.is_empty() => return Err(NetMissing::Why("NET: NO CARD")),
                Ok(Ok(cards)) => {
                    let (sent, received) = cards.as_slice().iter().fold((0u64, 0u64), |(s, r), c| (s.wrapping_add(c.sent), r.wrapping_add(c.received)));
                    let wireless = cards.as_slice().iter().filter(|c| c.wireless).count();
                    return Ok((sent, received, NET_SOURCES[0], Some((cards.len(), wireless))));
                }
                Ok(Err(mind::idl::shell::Error::Unavailable)) => why = "NET: NO NETWORK STACK",
                Err(mind::sys::Error::Other(mind::abi::ERR_TIMEOUT)) => (*slow, busy) = (true, true),
                Ok(Err(_)) | Err(_) => {}
            }
        }
    }
    match holds(SLOT_NET).then(|| mind::idl::net::counters(Endpoint(SLOT_NET))) {
        Some(Ok(c)) => Ok((c.sent, c.received, NET_SOURCES[1], None)),
        _ if busy => Err(NetMissing::Quiet),
        _ => Err(NetMissing::Why(why)),
    }
}

// Only a device link or a joined station. The compositor owns the separate Effector mark.
fn phone_link() -> Option<phone_status::Link> {
    use mind::idl::{net, wifi, wire};
    let cable = holds(SLOT_NET).then(|| wire::with_timeout(20, || net::info(Endpoint(SLOT_NET)).ok()?.ok().map(|i| i.link))).flatten();
    let station = holds(SLOT_WIFI).then(|| wire::with_timeout(20, || wifi::status(Endpoint(SLOT_WIFI)).ok().map(|s| s.state == wifi::State::Joined))).flatten();
    phone_status::Link::read(cable, station)
}

// The name the kernel's task list gives task `pid`, through sysmon: the owner's list of programs given a whole screen
// names them by it, never by a window's title (100005-APP-0213).
fn task_name(pid: u64) -> Option<String> {
    let mut start = 0;
    loop {
        let list = mind::idl::sysinfo::tasks(Endpoint::SYSINFO, start).ok()?.ok()?;
        let tasks = list.as_slice();
        if let Some(task) = tasks.iter().find(|t| t.pid == pid) { return Some(String::from(task.name.as_str())); }
        if tasks.len() < 40 { return None; }
        start += tasks.len() as u32;
    }
}

fn cpu_times() -> Option<(u64, u64)> {
    let list = mind::idl::sysinfo::cpus(Endpoint::SYSINFO, 0).ok()?.ok()?;
    Some(list.as_slice().iter().filter(|c| c.online).fold((0, 0), |(busy, idle), c| (busy + c.busy_ns, idle + c.idle_ns)))
}

// The background's pixels in the cells `cells` (indices in a grid `cols` wide and `count` cells large, of `cell`
// pixels, in order): neighbours in a row as one rectangle, filled by runs of one colour (000-APP-0091). A reef's cell
// that `shown` holds as it is now is kept (000-APP-0188). How many cells it painted, and how many it kept.
// On a lent desk, each cell painted is in `damage` (177-APP-0094).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn paint(screen: &Screen, rows: &Pixels, origin: (usize, usize), cell: (usize, usize), cols: usize, visibility: &[u8], cells: impl Iterator<Item = usize>, backdrop: &Backdrop,
         damage: &mut Damage, shown: &mut Drawn<wm::aquarium::Cell>) -> (usize, usize) {
    let mut fill = |x: usize, y: usize, w: usize, h: usize, colour: u32| screen.fill(x, y, w, h, colour);
    let (mut painted, mut kept, mut run): (usize, usize, Option<(usize, usize)>) = (0, 0, None); // the run of cells: its first and its length
    let mut flush = |run: (usize, usize)| {
        let (first, length) = run;
        backdrop.blocks(origin.0 + first % cols * cell.0, origin.1 + first / cols * cell.1, length * cell.0, cell.1, &mut fill);
    };
    for index in cells {
        // The reef's cell as drawn last time stays; under the information it is drawn each time.
        let reef = backdrop.cell(index % cols, index / cols);
        let over = backdrop.over(index % cols, index / cols);
        if !shown.draw(index, visibility.len(), reef.filter(|_| !over)) {
            kept += 1;
            if let Some(done) = run.take() { flush(done); }
            continue;
        }
        painted += 1;
        damage.cell(index, cols, origin, cell);
        // The reef's glyph in its cell (000-APP-0171), the information's pixels over it where they are drawn; the frame's
        // pixels elsewhere.
        let fade = visibility[index];
        let tint = |rgb| if fade == 100 { rgb } else { wm::shortcuts::tint(rgb, fade) };
        if let Some(c) = reef {
            if let Some(done) = run.take() { flush(done); }
            let (x, y) = (origin.0 + index % cols * cell.0, origin.1 + index / cols * cell.1);
            // a cell of the 8 × 16 font a row at a time (000-APP-0188); any other, or one off the edge, a pixel at a time
            if cell != (8, 16) || !rows.glyph(x, y, mind::font16::glyph(c.ch as char), tint(c.fg), tint(c.bg)) {
                screen.glyph_cell(x, y, cell.0, cell.1, c.ch as char, tint(c.fg), Some(tint(c.bg)));
            }
            if over {
                backdrop.blocks(x, y, cell.0, cell.1, &mut |x, y, w, h, colour| if colour != CLEAR { screen.fill(x, y, w, h, tint(colour)) });
            }
            continue;
        }
        if fade < 100 {
            if let Some(done) = run.take() { flush(done); }
            let (x, y) = (origin.0 + index % cols * cell.0, origin.1 + index / cols * cell.1);
            backdrop.blocks(x, y, cell.0, cell.1, &mut |x, y, w, h, colour| screen.fill(x, y, w, h, tint(colour)));
            continue;
        }
        run = match run {
            Some((first, length)) if first + length == index && index % cols != 0 => Some((first, length + 1)),
            Some(done) => { flush(done); Some((index, 1)) }
            None => Some((index, 1)),
        };
    }
    if let Some(done) = run { flush(done); }
    (painted, kept)
}

// wm's cells as the aquarium draws on them (000-APP-0171), then its start in the log, and what stands in when its memory
// was refused.
fn place_reef(backdrop: &mut Backdrop, term: &Terminal, cell: (usize, usize)) -> Option<String> {
    let (_, x, y) = term.screen()?;
    let problem = backdrop.place(Cells { origin: (x, y), size: cell, cols: term.cols(), rows: term.rows() });
    reef_line(backdrop);
    problem
}

// `[WM] AQUARIUM SEED 3 (RANDOM): TRAVEL ON 160X50 CELLS, 181 KIB, 10 FRAMES A SECOND` when a reef started or its
// motion changed: the seed gives the same reef again (`aquarium-seed`).
fn reef_line(backdrop: &mut Backdrop) {
    if !core::mem::take(&mut backdrop.started) { return; }
    let Some(scene) = backdrop.scene.as_ref() else { return };
    let motion = wm::aquarium::MOTIONS.iter().find(|m| m.1 == scene.settings.motion).map_or("aquarium", |m| m.0).to_uppercase();
    let grid = scene.grid();
    mind::println!("[WM] AQUARIUM SEED {} ({}): {} ON {}X{} CELLS, {} KIB, {} FRAMES A SECOND", scene.seed, if scene.settings.seed.is_some() { "SET" } else { "RANDOM" }, motion,
                   grid.cols, grid.rows, scene.workspace() / 1024, scene.settings.fps);
}

// The fish the aquarium follows and Showcase's phase, each when it changed, and a fish number no fish has (000-APP-0172):
// `[WM] AQUARIUM FOLLOWS FISH 7 (CLOWN, 0.94 LONG)`, `[WM] AQUARIUM SHOWCASE: FISH`. The Settings page learns the live
// fish's numbers from it.
fn fish_lines(backdrop: &mut Backdrop, manager: &mut Wm) {
    let Some(scene) = backdrop.scene.as_mut() else { return };
    if let Some(n) = scene.refused.take() {
        let kept = scene.world().followed().map_or(String::from("the camera goes on"), |f| format!("fish {} followed", f.0));
        mind::println!("[WM] AQUARIUM FOLLOW {} REFUSED: NO FISH HAS THAT NUMBER; {}", n, kept.to_uppercase());
    }
    let (follow, phase) = scene.news();
    match follow {
        Some(Some((tag, design, length))) => mind::println!("[WM] AQUARIUM FOLLOWS FISH {} ({}, {}.{:02} LONG)", tag, format!("{:?}", design).to_uppercase(), length >> 16, ((length & 0xFFFF) * 100) >> 16),
        Some(None) => mind::println!("[WM] AQUARIUM FOLLOWS NO FISH: THE CAMERA TRAVELS"),
        None => {}
    }
    if let Some((phase, station)) = phase {
        let name = match phase {
            wm::aquarium::Phase::Anemone => format!("ANEMONE {}", station),
            wm::aquarium::Phase::Travel => String::from("TRAVEL"),
            wm::aquarium::Phase::ToFish => String::from("TO A FISH"),
            wm::aquarium::Phase::Fish => String::from("FISH"),
            wm::aquarium::Phase::FromFish => String::from("FROM THE FISH"),
            wm::aquarium::Phase::Return => format!("TO ANEMONE {}", station),
        };
        mind::println!("[WM] AQUARIUM SHOWCASE: {}", name);
    }
    if let Some(mind) = scene.mind_news() { mind::println!("[WM] AQUARIUM INTELLIGENCE {}", mind_line(mind, &scene.brain)); }
    // The tilt (100005-APP-0206): its state when it changed, and each shrimp its fish or camera ate.
    let (state, caught) = scene.tilt_news();
    let steer = scene.settings.steer.name().to_uppercase();
    match state {
        Some(wm::aquarium::TiltState::Off) => mind::println!("[WM] AQUARIUM STEER OFF: THE FISH AND THE CAMERA SWIM BY THEMSELVES"),
        Some(wm::aquarium::TiltState::NoSensor) => mind::println!("[WM] AQUARIUM STEER {}: NO TILT SENSOR READING YET, NOTHING IS STEERED", steer),
        Some(wm::aquarium::TiltState::Steering) => mind::println!("[WM] AQUARIUM STEER {}: THE TILT STEERS THE FISH FOLLOWED IN FISH-EYE AND THE CAMERA IN TRAVEL", steer),
        Some(wm::aquarium::TiltState::Quiet) => mind::println!("[WM] AQUARIUM STEER {}: NO TILT READING FOR 1 S; LEVEL", steer),
        None => {}
    }
    if let Some(n) = caught { mind::println!("[WM] AQUARIUM SHRIMP EATEN: {}", n); }
    (manager.fish, manager.tilt) = (scene.world().tags(), scene.sensed());
    if let Mode::Settings(settings) = &mut manager.mode { (settings.fish, settings.tilt) = (manager.fish.clone(), manager.tilt); }
}

// The fish's intelligence as the log says it, at the start and when it changed (000-APP-0174): `OFF: THE FISH STEER BY
// THEIR RULES`, `ON REFUSED: NO NPU BACKEND ON MIND CORE YET; …`, `ON: CPU, STEERING-V1, …`.
fn mind_line(mind: wm::aquarium::Mind, chosen: &wm::aquarium::brain::Brain) -> String {
    use wm::aquarium::{brain, Refusal};
    const RULES: &str = "THE FISH STEER BY THEIR RULES";
    match mind {
        None => format!("OFF: {}", RULES),
        Some(Err(Refusal::Backend(b))) => format!("ON REFUSED: NO {} BACKEND ON MIND CORE YET; {}", b.name().to_uppercase(), RULES),
        Some(Err(Refusal::Memory)) => format!("ON REFUSED: NO MEMORY FOR THE STEERING MODEL; {}", RULES),
        Some(Ok(b)) => format!("ON: {}, STEERING-V1, EACH FISH AT MOST {} TIMES A SECOND, AT MOST {} DECISIONS A STEP WITHIN {} US", b.name().to_uppercase(),
                               chosen.rate(), brain::PER_STEP, chosen.budget_us()),
    }
}

// The background's frame time, logged at the first frame and then once a minute (000-APP-0091): what drawing it and
// putting it on the screen took, on average and at most. With the aquarium, its scene's state and the free memory too
// (000-APP-0171).
#[derive(Default)]
struct FrameTimes { frames: usize, total_ms: usize, worst_ms: usize, since: usize, logged: bool }
impl FrameTimes {
    // Whether it logged.
    fn add(&mut self, ms: usize, now: usize, backdrop: &Backdrop, free: Option<u64>) -> bool {
        if self.frames == 0 { self.since = now; }
        (self.frames, self.total_ms, self.worst_ms) = (self.frames + 1, self.total_ms + ms, self.worst_ms.max(ms));
        if self.logged && now < self.since + 60_000 { return false; }
        mind::println!("[WM] BACKGROUND FRAME {} MS ON AVERAGE, {} MS AT MOST, {} FRAMES IN {} S ({}X{} BLOCKS OF {} PX)", self.total_ms / self.frames, self.worst_ms,
                       self.frames, (now - self.since) / 1000, backdrop.width, backdrop.height, backdrop.unit);
        if let Some(scene) = backdrop.scene.as_ref() {
            let world = scene.world();
            mind::println!("[WM] AQUARIUM STEP {}: {} FISH ({} MADE, {} GONE), SEGMENT {}, {} MS DROPPED, {} KIB, {}", world.steps, world.fish.len(), world.made,
                           world.retired, world.origin, scene.dropped_ms, scene.workspace() / 1024, wm::background::memory_line(free));
            mind::println!("[WM] AQUARIUM FOOD: {} MORSELS HERE, {} EATEN", world.morsels_here(), world.eaten);
            // The intelligence's work and cost while on (000-APP-0174).
            if let (Some(Ok(backend)), b) = (scene.mind(), &scene.brain) {
                mind::println!("[WM] AQUARIUM BRAIN {}: {} DECISIONS, {} PUT OFF, {} WAITING, {} US A STEP ON AVERAGE, {} US AT MOST", backend.name().to_uppercase(), b.made,
                               b.put_off, b.waiting(), b.spent_us / b.steps.max(1), b.worst_us);
            }
        }
        *self = FrameTimes { logged: true, ..FrameTimes::default() };
        true
    }
}

// The pointer's size and colour as the log says them: `[WM] POINTER SIZE 200% (AUTO): 16X24 PIXELS, WHITE`.
fn pointer_line(config: &Config, scale: u16) -> String {
    if config.pointer == Some(wm::pointer::NONE) { return String::from("[WM] POINTER: NONE DRAWN, ITS EVENTS TAKEN (pointer = none)"); }
    let percent = wm::pointer::percent(config.pointer, scale);
    let (w, h) = wm::pointer::size(percent);
    let colour = wm::pointer::COLOURS.get(config.pointer_colour).map_or("white", |c| c.0);
    format!("[WM] POINTER SIZE {}%{}: {}X{} PIXELS, {}", percent, if config.pointer.is_none() { " (AUTO)" } else { "" }, w, h, colour.to_uppercase())
}

// The pointer at (x, y), `size` pixels large in colour `colour` (000-APP-0061).
// The pixels the pointer at (x, y) of `size` covers, row by row, within the screen.
fn save_under(screen: &Screen, x: usize, y: usize, size: (usize, usize)) -> Vec<u32> {
    let (w, h) = (size.0.min(screen.width.saturating_sub(x)), size.1.min(screen.height.saturating_sub(y)));
    (0..h).flat_map(|row| (0..w).map(move |col| (col, row))).map(|(col, row)| screen.get(x + col, y + row)).collect()
}

// Those pixels put back where they were.
fn put_under(screen: &Screen, x: usize, y: usize, size: (usize, usize), under: &[u32]) {
    let (w, h) = (size.0.min(screen.width.saturating_sub(x)), size.1.min(screen.height.saturating_sub(y)));
    if under.len() != w * h { return; }
    for row in 0..h { for col in 0..w { screen.pixel(x + col, y + row, under[row * w + col]); } }
}

// The time since a frame's drawing began.
struct Elapsed(u64);
impl Elapsed {
    fn start() -> Self { Elapsed(mind::time::monotonic_ns()) }
    fn elapsed(&self) -> u64 { mind::time::monotonic_ns().saturating_sub(self.0) }
}

// What frames after input cost (215-PRT-0018): those that drew the pointer alone, and those that drew the rest too,
// logged every MOVES_LOGGED of them.
#[derive(Default)]
struct Moves { alone: (u64, u64), full: (u64, u64) }
const MOVES_LOGGED: u64 = 500;
impl Moves {
    fn add(&mut self, alone: bool, ns: u64) { let s = if alone { &mut self.alone } else { &mut self.full }; s.0 += 1; s.1 += ns; }
    fn line(&mut self) -> Option<String> {
        if self.alone.0 + self.full.0 < MOVES_LOGGED { return None; }
        let avg = |s: (u64, u64)| if s.0 == 0 { 0 } else { s.1 / s.0 / 1000 };
        let line = format!("[WM] FRAMES AFTER INPUT: {} WITH THE POINTER ALONE, AVERAGE {} US; {} WITH THE REST, AVERAGE {} US", self.alone.0, avg(self.alone), self.full.0, avg(self.full));
        *self = Moves::default();
        Some(line)
    }
}

fn draw_pointer(screen: &Screen, x: usize, y: usize, size: (usize, usize), colour: usize) {
    for row in 0..size.1 {
        for col in 0..size.0 {
            if let Some(color) = wm::pointer::pixel(size, colour, col, row) { screen.pixel(x + col, y + row, color); }
        }
    }
}

// The pointer alone moved to `to` (215-PRT-0018): the pixels it covered put back, those it now covers kept, it drawn
// there; false when it is not shown or did not move.
fn move_pointer(screen: &Screen, shown: &mut Option<(usize, usize, (usize, usize))>, under: &mut Vec<u32>, to: (usize, usize), colour: usize, damage: &mut Damage) -> bool {
    let Some((sx, sy, size)) = shown.as_mut() else { return false };
    if (*sx, *sy) == to { return false; }
    put_under(screen, *sx, *sy, *size, under);
    damage.add((*sx, *sy, size.0, size.1));
    (*sx, *sy) = to;
    *under = save_under(screen, to.0, to.1, *size);
    draw_pointer(screen, to.0, to.1, *size, colour);
    damage.add((to.0, to.1, size.0, size.1));
    true
}

// What was drawn shown on a lent desk's screens; a desk refused for good gives way to wm's own screen.
fn present(lent: &mut Option<Lent>, damage: &mut Damage, rebuild: &mut bool, refused: &mut Option<u32>) {
    let Some(l) = lent.as_mut() else { return };
    match show_desk(l, damage, mind::time::uptime_ms()) {
        Shown::Done => {}
        Shown::Relay => { mind::println!("[WM] DESK STALE: THE SCREENS CHANGED, LAID OUT AGAIN"); *rebuild = true; }
        Shown::Refused(why) => {
            mind::println!("[WM] DESK {}: THE FIRST SCREEN ALONE UNTIL THE SCREENS CHANGE", why);
            *refused = Some(l.generation);
            *rebuild = true;
        }
    }
}

// Between a frame's parts (205-APP-0193): the input that came kept for the loop's next pass, and a move drawn at once,
// its stages in the trace; a batch that moved nothing waits for the next pass's frame and is counted there.
struct Between<'a> { held: &'a mut wm::bands::Held<(Input, Option<(usize, usize)>)>, stamps: &'a mut wm::latency::Stamps, latency: &'a mut wm::latency::Latency }

impl Between<'_> {
    #[allow(clippy::too_many_arguments)]
    fn poll(&mut self, screen: &Screen, shown: &mut Option<(usize, usize, (usize, usize))>, under: &mut Vec<u32>, (px, py): (&mut usize, &mut usize), origin: (usize, usize),
            visible: bool, colour: usize, damage: &mut Damage, lent: &mut Option<Lent>, rebuild: &mut bool, refused: &mut Option<u32>) {
        let polled = mind::time::monotonic_ns();
        // Each with the pointer's pixel as it was read, for a pixel window's click (205-KRN-0394).
        let n = self.held.take(|| mind::input::read_input().map(|input| (input, mind::input::pointer_pixel()))) as u32;
        let read = mind::time::monotonic_ns();
        let waiting = self.stamps.waiting(polled);
        if self.held.room() { self.stamps.read(read); }
        if n == 0 { return; }
        if let Some((gx, gy)) = mind::input::pointer_pixel() { (*px, *py) = (origin.0 + gx, origin.1 + gy); }
        if visible && move_pointer(screen, shown, under, (*px, *py), colour, damage) {
            present(lent, damage, rebuild, refused);
            self.latency.add(wm::latency::Pass { waiting, to_frame: 0, frame: mind::time::monotonic_ns().saturating_sub(read), events: n, background: true });
        } else {
            self.held.since = self.held.since.or(Some(polled));
            self.held.counted += n;
        }
    }
}

// The desk wm draws for the compositor to show across the screens (177-APP-0094, display.wit 1.7): its memory, the
// generation and the screens it was laid for (in pixels, the first first, with their names), whether the compositor
// took it, and when to offer it again after a refusal.
struct Lent { pages: Pages, generation: u32, size: (usize, usize), screens: Vec<Px>, names: Vec<String>, taken: bool, retry: usize }

impl Lent {
    // Its screens by name and place in pixels, the first first, for Settings' screen page (177-APP-0094).
    fn named(&self) -> Vec<wm::settings::DeskScreen> {
        self.names.iter().zip(&self.screens).map(|(name, &(x, y, width, height))| wm::settings::DeskScreen { name: name.clone(), x, y, width, height }).collect()
    }
    // A desk of `desk`'s size, or None with no screen or without the memory.
    fn new(desk: &display::Desk) -> Option<Self> {
        let (w, h) = (desk.width as usize, desk.height as usize);
        let list: Vec<&display::Screen> = desk.screens.as_slice().iter().filter(|s| s.first).chain(desk.screens.as_slice().iter().filter(|s| !s.first)).collect();
        if w == 0 || h == 0 || list.is_empty() { return None; }
        let pages = Pages::new(w * h * 4)?;
        let screens = list.iter().map(|s| (s.x as usize, s.y as usize, s.width as usize, s.height as usize)).collect();
        Some(Self { pages, generation: desk.generation, size: (w, h), screens, names: list.iter().map(|s| String::from(s.name.as_str())).collect(), taken: false, retry: 0 })
    }
    // Its pixels as a screen: `size`, the stride its width.
    fn screen(&self) -> Screen { unsafe { Screen::at(self.pages.address() as *mut u32, self.size.0, self.size.1, self.size.0) } }
    // The same pixels for cells drawn a row at a time.
    fn pixels(&self) -> Pixels { unsafe { Pixels::at(self.pages.address() as *mut u32, self.size.0, self.size.1, self.size.0) } }
    // The first screen's rectangle on it.
    fn first(&self) -> Px { self.screens.first().copied().unwrap_or((0, 0, self.size.0, self.size.1)) }
    // `3286X1080, GENERATION 4: boot 1920X1080 AT 1366,0; HDMI-A-1 1366X768 AT 0,0`
    fn line(&self) -> String {
        let screens: Vec<String> = self.screens.iter().zip(&self.names).map(|(&(x, y, w, h), name)| format!("{} {}X{} AT {},{}", name, w, h, x, y)).collect();
        format!("{}X{}, GENERATION {}: {}", self.size.0, self.size.1, self.generation, screens.join("; "))
    }
}

// The log's line for the desk: `DESK 3286X1080, GENERATION 4: … DRAWN BY WM (desk = auto)`, or why wm draws its own
// screen alone.
fn desk_said(seen: Option<&display::Desk>, lent: Option<&Lent>, mode: background::Lend) -> String {
    let mode = background::LENDS.iter().find(|l| l.1 == mode).map_or("auto", |l| l.0);
    match (seen, lent) {
        (_, Some(l)) => format!("DESK {} DRAWN BY WM (desk = {})", l.line(), mode),
        (None, None) => String::from("DESK: NO ANSWER FROM THE COMPOSITOR (display.wit 1.8): THE FIRST SCREEN ALONE"),
        (Some(d), None) if background::LENDS.iter().any(|l| l.0 == mode && l.1.lends(d.screens.len())) =>
            format!("DESK {}X{}: NO MEMORY FOR IT, OR THE COMPOSITOR REFUSED IT: THE FIRST SCREEN ALONE", d.width, d.height),
        (Some(d), None) => format!("DESK: {} SCREEN{}, NOT LENT (desk = {}): THE OTHERS SHOW THE FIRST", d.screens.len(), if d.screens.len() == 1 { "" } else { "S" }, mode),
    }
}

// What a frame changed, shown on the screens it is on (177-APP-0094): the desk offered first (the compositor shows all of
// it then), then one rectangle for each screen the frame changed.
enum Shown { Done, Relay, Refused(String) }
fn show_desk(l: &mut Lent, damage: &mut Damage, now: usize) -> Shown {
    use display::DeskError;
    if !l.taken {
        if now < l.retry { return Shown::Done; }
        let Ok(handle) = l.pages.share() else { return Shown::Refused(String::from("ITS MEMORY COULD NOT BE SHARED")) };
        let answer = mind::idl::wire::with_timeout(DESK_MS, || display::desk_surface(DISPLAY, l.generation, handle));
        let _ = mind::ipc::drop_cap(handle); // the compositor maps its own
        return match answer {
            Ok(Ok(())) => { l.taken = true; damage.take(); mind::println!("[WM] DESK LENT: {}", l.line()); Shown::Done }
            // Not in front: offered again a moment later.
            Ok(Err(DeskError::Denied)) => { l.retry = now + LEND_MS; Shown::Done }
            Ok(Err(DeskError::Stale)) => Shown::Relay,
            Ok(Err(error)) => Shown::Refused(format!("REFUSED ({:?})", error)),
            Err(error) => { l.retry = now + LEND_MS; mind::println!("[WM] DESK: NO ANSWER TO desk-surface ({:?}); OFFERED AGAIN", error); Shown::Done }
        };
    }
    for (x, y, w, h) in damage.take() {
        let at = |v: usize| v.min(u16::MAX as usize) as u16;
        match mind::idl::wire::with_timeout(DESK_MS, || display::desk_drawn(DISPLAY, at(x), at(y), at(w), at(h))) {
            Ok(Ok(())) => {}
            Ok(Err(DeskError::Stale)) => return Shown::Relay,
            // The lease is gone: the desk is offered again.
            Ok(Err(_)) => { l.taken = false; return Shown::Done; }
            Err(error) => { mind::println!("[WM] DESK: NO ANSWER TO desk-drawn ({:?})", error); damage.all(); return Shown::Done; }
        }
    }
    Shown::Done
}

// Full-screen diagnostic on the current surface only. Return to the normal loop on a turn or lost lease.
fn check_panel(screen: &Screen, lent: &mut Option<Lent>, damage: &mut Damage,
               held: &mut wm::bands::Held<(Input, Option<(usize, usize)>)>, pressed: bool) {
    let mut probe = panel_grid::Probe::new(mind::time::uptime_ms(), pressed);
    let (w, h) = (screen.width, screen.height);
    let (mut shown, mut poll) = (None, 0);
    while let Some(page) = probe.page(mind::time::uptime_ms()) {
        let now = mind::time::uptime_ms();
        if now >= poll {
            poll = now + 500;
            if holds(SLOT_DISPLAY) && mind::idl::wire::with_timeout(50, || display::panel_lit(DISPLAY)).ok() == Some(false) { break; }
            if let Some(l) = lent.as_ref() {
                if desk_now().is_some_and(|d| d.generation != l.generation) { break; }
            }
        }
        if shown != Some(page) {
            panel_grid::draw(page, w, h, |x,y,c| screen.pixel(x,y,c), |x,y,s| {
                screen.text16(x, y, s, panel_grid::WHITE, Some(0x081522));
            });
            damage.all();
            shown = Some(page);
            mind::println!("[WM] PANEL GRID {}X{} PAGE {}", w, h, page + 1);
        }
        if let Some(l) = lent.as_mut() {
            if !matches!(show_desk(l, damage, now), Shown::Done) { break; }
        }
        let input = held.pop().map(|i| i.0).or_else(mind::input::read_input);
        let stay = match input {
            Some(Input::Pointer(p)) => probe.touch(now, p.buttons != 0),
            Some(Input::Key(k)) if k.pressed => match k.key {
                KEY_ESC | KEY_MENU => false,
                KEY_ENTER | KEY_RIGHT => probe.next(now),
                _ if k.ch == Some(' ') => probe.next(now),
                _ => true,
            }
            Some(_) => true,
            None => { mind::time::sleep(40); true }
        };
        if !stay { break; }
    }
    mind::println!("[WM] PANEL GRID END");
}

// The desk now, as the compositor lays it out; None without its client or its answer.
fn desk_now() -> Option<display::Desk> {
    if !holds(SLOT_DISPLAY) { return None; }
    mind::idl::wire::with_timeout(DESK_MS, || display::screens(DISPLAY)).ok()
}

// wm's cells over the desk's screens, the grid of `term` starting at pixel `origin` (Terminal centres it); one screen,
// the grid, without a desk.
fn layout_of(lent: Option<&Lent>, term: &Terminal, cell: (usize, usize), origin: (usize, usize)) -> wm::screens::Layout {
    let (cols, rows) = (term.cols(), term.rows());
    let Some(l) = lent else { return wm::screens::layout((cols, rows), &[]) };
    wm::screens::from_pixels((cols * cell.0, rows * cell.1), &placed_of(l, origin), cell)
}

// The desk's screens in pixels of the grid that starts at pixel `origin`, the first first.
fn placed_of(l: &Lent, origin: (usize, usize)) -> Vec<wm::screens::Placed> {
    let clip = |at: usize, len: usize, o: usize| (at.saturating_sub(o), (at + len).saturating_sub(o.max(at)));
    l.screens.iter().enumerate().map(|(i, &(x, y, w, h))| {
        let ((x, width), (y, height)) = (clip(x, w, origin.0), clip(y, h, origin.1));
        wm::screens::Placed { x, y, width, height, first: i == 0 }
    }).collect()
}

mind::entry!(main);

// A line of the shell's commands (shell.wit `run`): its last line of output, or why there is none.
fn shell_line(line: &str) -> Result<String, String> {
    let mut out = alloc::vec![0u8; 512];
    match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::run(Endpoint(SLOT_SHELL), line, &mut out)) {
        Ok(Ok(n)) => Ok(String::from(core::str::from_utf8(&out[..n.min(out.len())]).unwrap_or("").lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim())),
        Ok(Err(error)) => Err(format!("The shell did not run {} ({:?})", line, error)),
        Err(error) => Err(format!("The shell did not answer {} ({:?})", line, error)),
    }
}

// The levels as the shell's `volume` and `mic` say them, or the line saying why there are none (no device).
fn sound_levels() -> Result<wm::settings::Sound, String> {
    if !holds(SLOT_SHELL) { return Err(String::from("Reading the levels needs the shell's commands, which wm does not hold")); }
    let volume = shell_line("volume")?;
    wm::settings::sound(&volume, &shell_line("mic")?).ok_or(volume)
}

// The sound page's levels, or the shell's line.
fn show_sound(settings: &mut wm::settings::Settings) -> bool {
    let (sound, note) = match sound_levels() { Ok(s) => (Some(s), None), Err(why) => (None, Some(why)) };
    let changed = sound != settings.sound || note != settings.sound_note;
    (settings.sound, settings.sound_note) = (sound, note);
    changed
}

// The shell's line on the proxy-only mode, which `netpolicy` prints last (104000-APP-0183); None without its commands,
// an answer or the line.
fn proxy_mode() -> Option<String> {
    if !holds(SLOT_SHELL) { return None; }
    let mut out = alloc::vec![0u8; 7000];
    let n = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::run(Endpoint(SLOT_SHELL), "netpolicy", &mut out)).ok()?.ok()?;
    let text = core::str::from_utf8(&out[..n.min(out.len())]).ok()?;
    text.lines().rev().map(str::trim).find(|l| wm::proxymode::parse(l).is_some()).map(String::from)
}

// The machine's name as the shell says it (shell.wit 1.11, 000-APP-0123); None without its commands or an answer.
fn machine_name() -> Option<String> {
    if !holds(SLOT_SHELL) { return None; }
    mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::hostname(Endpoint(SLOT_SHELL))).ok()?.ok().map(|name| String::from(name.as_str()))
}

// The network page's country, read through wm's client of the station (wifi.wit 1.1 and 1.2, 550-APP-0082): it only
// reads. None without a station or an answer within STATION_MS.
fn wifi_country() -> Option<wm::settings::WifiCountry> {
    use mind::idl::wifi;
    use wm::settings::{Origin, WifiCountry};
    if !holds(SLOT_WIFI) { return None; }
    let (s, o) = mind::idl::wire::with_timeout(STATION_MS, || Some((wifi::country(Endpoint(SLOT_WIFI)).ok()?, wifi::country_origin(Endpoint(SLOT_WIFI)).ok()?)))?;
    let origin = match o.origin { wifi::Origin::None => Origin::None, wifi::Origin::Chosen => Origin::Chosen, wifi::Origin::World => Origin::World,
                                  wifi::Origin::Detected => Origin::Detected { announced: o.announced, heard: o.heard } };
    let applied = if s.state == wifi::CountryState::Applied { String::from(s.applied.as_str()) } else { String::new() };
    let refused = if s.state == wifi::CountryState::Failed { String::from(s.asked.as_str()) } else { String::new() };
    Some(WifiCountry { applied, refused, catalogue: !s.catalogue.as_str().is_empty(), origin })
}

// The date page's clock as the clocks show it: local, and its zone (000-APP-0099).
fn show_clock(settings: &mut wm::settings::Settings) {
    let local = mind::rtc::local_date_time();
    settings.set_now(local.map(|(date, _)| date), local.map(|(_, seconds)| seconds as usize));
    settings.zone = mind::rtc::zone().minutes();
}
fn main(info: &'static BootInfo) {
    mind::about!("wm — window manager: programs in windows side by side (text and pixel windows), moved, resized and snapped.\nUsage: wm [program ...]   (wm fm fm clock dzen-clock; with arguments, a comma after each: wm fm data, edit ram:a.txt;\n       one alone too: wm pixwin -c 1,)\n       wm reef [seconds] [key=value ...]   the aquarium for that long (60 s) with data/wm.conf's keys and these over them, unsaved;\n       its frames a second, the fish and the points drawn every 10 s and in sum, then wm leaves (wm reef 120 aquarium-detail=low)\nAlt+Tab next window, Alt+arrows halves, Alt+1..4 quarters, Alt+Enter maximize, Alt+F full screen, Alt+L the windows,\nAlt+M move/resize, Alt+W close, Alt+R run, Alt+H keys, Alt+Q leave (the programs keep running), Alt+X close all.\nThe mouse drags titles and corners.");
    if !holds(SLOT_WINDOW) { mind::println!("[WM] NO WINDOW BROKER CLIENT: START WM FROM THE SHELL"); return; }
    // `wm reef SECONDS [key=value ...]`: a repeatable run of the aquarium, then wm leaves (000-APP-0180).
    let run = match wm::reefrun::asked(mind::process::args_str()) {
        Some(Err(why)) => { mind::println!("[WM] {}", why); return; }
        asked => asked.and_then(Result::ok),
    };
    match api::attach(BROKER) {
        Ok(Ok(_)) => {}
        Ok(Err(api::Error::Busy)) => { mind::println!("[WM] ANOTHER WINDOW MANAGER IS ATTACHED"); return; }
        other => { mind::println!("[WM] ATTACH FAILED: {:?}", other); return; }
    }
    if holds(SLOT_FILE) { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let Some(own) = Screen::new(info) else { return };
    let mut board = poco_panel::margins(matches!(info.boot_slot.slot, BOOT_SLOT_A | BOOT_SLOT_B), (info.width, info.height));
    let phone = board.is_some();
    let mut margin_retry = phone_status::MarginRetry::default();
    let config = match &run {
        None => read_config_or(if phone { Config::phone_defaults } else { Config::default }),
        Some(run) => {
            let (config, problems) = wm::reefrun::over(&read_config_or(Config::default), run);
            for problem in problems { mind::println!("[WM] REEF RUN: {}", problem); }
            mind::println!("[WM] REEF RUN {} S, data/wm.conf's settings{}{} (not saved)", run.seconds, if run.lines.is_empty() { "" } else { " with " },
                           run.lines.lines().collect::<Vec<_>>().join("; "));
            config
        }
    };
    // The desk over every screen (177-APP-0094): wm draws it and lends it to the compositor where wm.conf's `desk` says
    // so (`auto`: with more than one screen); else its own screen, which the first shows and the others mirror.
    let mut seen = desk_now();
    let mut lent = seen.as_ref().filter(|d| phone || config.desk.lends(d.screens.len())).and_then(Lent::new);
    mind::println!("[WM] {}", desk_said(seen.as_ref(), lent.as_ref(), config.desk));
    let mut screen = lent.as_ref().map_or(own, Lent::screen);
    let own_rows = unsafe { Pixels::at(info.fb_ptr, info.width, info.height, info.stride) };
    let mut row_pixels = lent.as_ref().map_or(own_rows, Lent::pixels);
    // The first screen's pixels, for the scale and Settings.
    let mut pixels = lent.as_ref().map_or((own.width, own.height), |l| { let f = l.first(); (f.2, f.3) });
    // The scale as data/wm.conf says, or auto for this screen (000-APP-0061).
    let (mut backdrop, problem) = backdrop(config, &screen);
    backdrop.area = lent.as_ref().map(Lent::first);
    let mut scale = wm::scale::resolve(backdrop.config.scale, pixels);
    let mut cell = wm::scale::cell(scale);
    let Some(mut term) = Terminal::scaled(screen, cell) else { return };
    let (_, mut x0, mut y0) = term.screen().unwrap();
    // The aquarium's seed when wm.conf says `random`: a new reef at each start, logged (000-APP-0171).
    backdrop.seed = mind::random::u64().unwrap_or_else(|| mind::time::uptime_ms() as u64) as u32;
    let problem = place_reef(&mut backdrop, &term, cell).or(problem);
    let mut manager = Manager { wm: Wm::new(term.cols(), term.rows()), lives: Vec::new(), generation: u64::MAX, saved: Vec::new(), recordings: Vec::new(), screens: (Vec::new(), 0, 0), unset: Vec::new(), leaving: None };
    fish_lines(&mut backdrop, &mut manager.wm);
    manager.wm.modes = screen_modes(info);
    // Apply the configured or rotated board margins once, in Wm::relayout (100005-APP-0198).
    manager.wm.safe = backdrop.config.safe_edges(board);
    if let Some([t, r, b, l, radius]) = manager.wm.safe { mind::println!("[WM] SAFE AREA {} {} {} {} PX, CORNERS {} PX", t, r, b, l, radius); }
    manager.wm.relayout(layout_of(lent.as_ref(), &term, cell, (x0, y0)), scale);
    manager.set_desk(named_screens(lent.as_ref(), seen.as_ref(), (own.width, own.height)), seen.as_ref().map_or(0, |d| d.generation));
    (manager.wm.pixels, manager.wm.scale, backdrop.zoom) = (pixels, scale, scale as usize);
    mind::println!("[WM] SCALE {}%{}: CELLS OF {}X{} PIXELS ON {}X{}", scale, if backdrop.config.scale.is_none() { " (AUTO)" } else { "" }, cell.0, cell.1, pixels.0, pixels.1);
    mind::println!("{}", pointer_line(&backdrop.config, scale));
    if let Some(problem) = problem { mind::println!("[WM] {}", problem); manager.wm.notice = Some(problem); }
    manager.wm.desk.background = backdrop.shown();
    manager.wm.background = backdrop.config.clone();
    mind::println!("[WM] BACKGROUND {}", backdrop.config.format().lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("; "));
    // Touch mode from the screen's own panel, unturned (100005-APP-0197): BootInfo's even on a turned desk.
    manager.wm.native = (info.width, info.height);
    manager.wm.touch = touch_line(&backdrop.config, manager.wm.native);
    manager.wm.sync_keyboard();
    // Whether the status line said that the shortcuts last for this session only (100005-APP-0203).
    let mut pins_warned = false;
    // The Run window's lines from the last wm (000-APP-0154).
    if let Ok(file) = mind::fs::File::open(wm::desk::RUNS_FILE) {
        let mut text = vec![0u8; file.size().min(wm::desk::RUNS * 260 + 128)];
        let n = file.read_at(0, &mut text).unwrap_or(0);
        wm::desk::runs_read(core::str::from_utf8(&text[..n]).unwrap_or(""), &mut manager.wm.runs);
        mind::println!("[WM] RUN HISTORY: {} LINES FROM data/wm-run.txt", manager.wm.runs.len());
    }
    // The desktop's cells that showed the background when the screen was last drawn, the clock and the CPU's times.
    let (mut shown_background, mut clock, mut cpu, mut next_pattern, mut next_info): (Vec<u8>, _, Option<(u64, u64)>, usize, usize) = (Vec::new(), mind::rtc::Clock::new(), None, 0, 0);
    let mut phone_info = phone_status::Status::default();
    let mut last_pattern = mind::time::uptime_ms();
    let mut frame_times = FrameTimes::default();
    let panel = holds(SLOT_DISPLAY) && (cfg!(feature = "panel-test") ||
        (cfg!(target_arch = "aarch64") && (info.width, info.height) == (720, 1650)));
    #[cfg(feature = "panel-test")]
    if panel && matches!(display::backlight(DISPLAY, false), Ok(Err(display::Error::Denied))) {
        mind::println!("[WM] PANEL TEST REPORT DENIED");
    }
    let mut sleep = panel_sleep::Sleep::default();
    let mut gravity = panel_sleep::GravityPoll::default();
    let mut tally = run.as_ref().map(|r| wm::reefrun::Tally::new(r, mind::time::uptime_ms() as usize));
    // What the background's frames spend their time on, and the reef's cells as last drawn (000-APP-0188).
    let started = mind::time::monotonic_ns();
    let mut spans = Spans { minute: Phases::new(started), part: tally.as_ref().map(|_| Phases::new(started)), all: tally.as_ref().map(|_| Phases::new(started)) };
    let mut reef_shown = Drawn::default();
    let mut next_clock = 0usize; // when Settings' date page reads the clock again
    let mut next_country = 0usize; // when Settings' network page reads the station's country again
    let mut next_sound = 0usize; // when its sound page reads the levels again
    // The sound page's microphone meter while it records (000-APP-0077), when it tries to start again, and whether its
    // first level was logged.
    let (mut mic_meter, mut next_meter, mut metered): (Option<meter::Meter>, usize, bool) = (None, 0, false);
    let mut keymap_asked = false; // whether Settings' keyboard page asked the shell for the layout, this time it is open
    let mut fresh_clock = 0usize; // until when the background's clock reads the RTC each second: the shell may set it
    manager.sync();
    // The battery's client: lent at the launch where there was room, else a copy of the shell's (shell.wit 1.4).
    if !holds(SLOT_BATTERY) && holds(SLOT_SHELL) {
        let asked = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::battery(Endpoint(SLOT_SHELL), SLOT_BATTERY));
        mind::println!("[WM] BATTERY CLIENT FROM THE SHELL: {}", match asked { Ok(Ok(())) => "LENT", Ok(Err(_)) => "NONE (NO BATTERY SERVICE)", Err(_) => "NO ANSWER" });
    }
    // The Wi-Fi station's client, a copy of the shell's for its Settings' `wifi` (shell.wit 1.5, 550-APP-0033).
    if !holds(SLOT_WIFI) && holds(SLOT_SHELL) {
        let asked = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::wifi(Endpoint(SLOT_SHELL), SLOT_WIFI));
        mind::println!("[WM] WI-FI CLIENT FROM THE SHELL: {}", match asked {
            Ok(Ok(())) => "LENT", Ok(Err(mind::idl::shell::Error::Unavailable)) => "NONE (NO STATION)", Ok(Err(_)) => "REFUSED", Err(_) => "NO ANSWER" });
    }
    // A safe start told by the shell (shell.wit 1.6, 000-APP-0086): on the status line until another notice, a click
    // opening the shell's window, where `svc start` starts what it left out.
    if holds(SLOT_SHELL) {
        if let Ok(Ok(notice)) = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::boot_notice(Endpoint(SLOT_SHELL))) {
            if !notice.as_str().is_empty() {
                let text = format!("{} (a click here opens the shell's window)", notice.as_str());
                mind::println!("[WM] {}", text);
                manager.wm.offer = Some((text.clone(), String::from(menu::SHELL)));
                manager.wm.notice = Some(text);
            }
        }
    }
    mind::println!("[WM] READY {}X{} WINDOWS {}", term.cols(), term.rows(), manager.lives.len());
    // `wm fm, fm data, clock` or `wm fm fm clock`: the programs to start.
    let args = if run.is_some() { "" } else { mind::process::args_str().trim() };
    // A dedicated POCO bench release may show the grids once on trial. Normal boots keep the desktop.
    let mut calibrate = phone && info.boot_slot.trial != 0 && option_env!("MIND_POCO_PANEL_GRID") == Some("1")
        && args.is_empty() && run.is_none();
    let commands: Vec<&str> = if args.contains(',') { args.split(',').map(str::trim).filter(|c| !c.is_empty()).collect() } else { args.split_whitespace().collect() };
    for command in commands {
        // A program that asks for what only the shell lends starts in its window, as from the menu.
        if let Some(text) = through_shell(command) { manager.wm.notice = Some(text); continue; }
        let result = launch(command, None);
        if let Err(error) = &result { mind::println!("[WM] {}", error); }
        manager.wm.notice = Some(result.map_or_else(|e| e, |s| s.message));
    }
    // A reef run reads no programs for the menu: their files, read between frames, would be in its frames' time
    // (000-APP-0188).
    let menu_started = mind::time::uptime_ms();
    let mut programs = None;
    let mut input_ms = 0usize;
    manager.wm.programs = if run.is_some() {
        vec![menu::Item::note("A run of the aquarium", "wm reef measures the aquarium alone: no programs are read for the menu")]
    } else if let Some(found) = option_env!("MIND_WM_CATALOGUE").and_then(menu::image_programs) {
        let items = menu::catalogue(&found);
        mind::println!("[WM] PROGRAMS: {} IN {} CATEGORIES IN {} MS (IMAGE)", found.len(), items.len(), mind::time::uptime_ms() - menu_started);
        items
    } else {
        programs = Some(Programs::new());
        vec![menu::Item::note("Looking for programs…", "wm is still reading the programs on the boot disk: they come here in a moment")]
    };
    manager.wm.shell = holds(SLOT_SHELL);
    manager.wm.lister = list_dir;
    if holds(SLOT_SHELL) { manager.wm.programs = menu::with_shell(core::mem::take(&mut manager.wm.programs)); }
    if run.is_none() { manager.wm.programs = menu::with_backgrounds(core::mem::take(&mut manager.wm.programs)); }
    mind::input::pointer(true);
    // The pointer's pixel on the screen: mind::input follows a mouse's movement or a tablet's position (issue 161).
    let middle = |lent: Option<&Lent>, screen: &Screen| lent.map_or((screen.width / 2, screen.height / 2), |l| { let f = l.first(); (f.0 + f.2 / 2, f.1 + f.3 / 2) });
    let (mut px, mut py) = middle(lent.as_ref(), &screen);
    // The pixel a finger wm holds back came down on (100005-APP-0197 item 4): its owed events go there.
    let mut finger_px = (px, py);
    // What each frame changed on the lent desk, the grid as it was last drawn there and its cursor; when the screens are
    // read again; whether to lay the desk out anew, and the generation the compositor refused a desk of (177-APP-0094).
    let mut damage = Damage::new(lent.as_ref().map_or(&[][..], |l| &l.screens[..]));
    let (mut last_cells, mut last_cursor): (Vec<mind::tui::Cell>, Option<(usize, usize)>) = (Vec::new(), None);
    let (mut next_screens, mut rebuild, mut refused): (usize, bool, Option<u32>) = (0, false, None);
    // Where the pointer was drawn last, and its size then; the pixels it covers (215-PRT-0018).
    let mut shown_pointer: Option<(usize, usize, (usize, usize))> = None;
    let mut under: Vec<u32> = Vec::new();
    let mut last_keys: Option<(Rect, _, _, _, _, _, _, _)> = None;
    let mut moves = Moves::default();
    // Where an input's time goes, a minute at a time (205-APP-0193).
    let (mut latency, mut stamps) = (wm::latency::Latency::new(started), wm::latency::Stamps::default());
    // Input read between a frame's bands, for the next pass (205-APP-0193).
    let mut held: wm::bands::Held<(Input, Option<(usize, usize)>)> = wm::bands::Held::default();
    let (mut free, mut total): (Option<u64>, Option<u64>) = (None, None); // the free memory the background shows
    // The frames as last read, and the traffic's line made from the two last samples (000-APP-0049); until when the
    // shell is not asked again after it did not answer in time (000-APP-0096).
    let (mut net_samples, mut net_text, mut net_logged): ([Option<(u64, u64, u64)>; 2], Option<String>, bool) = ([None; 2], None, false);
    let mut net_moves = wm::background::NetMoves::default();
    let mut net_why: Option<&'static str> = None; // the last reason without a rate the log named
    let mut shell_quiet_until = 0usize;
    let has_battery = holds(SLOT_BATTERY);
    let mut next_battery = 0;
    let mut next_hub = 0;
    let mut buttons = 0u8;
    let mut keyboard = phone_keys::Keyboard::default();
    let mut keyboard_size = None;
    let mut last_sync = 0usize;
    let mut shell_window: Option<u32> = None; // the shell's window, to be brought to the front once it shows
    let mut first = true;
    // The clipboard's manager copy the shell lent (000-APP-0032): wm names the program of the window in front, 0 while
    // its own menus, Settings or a move have the keys.
    let clip = holds(SLOT_CLIPBOARD).then_some(Endpoint(SLOT_CLIPBOARD));
    let mut clip_front: Option<u64> = None;
    loop {
        let mut relayout = first;
        let mut busy = false;
        // A whole screen's window whose new frame this pass hands on (window.wit 2.1).
        let mut handed = None;
        first = false;
        // The screens laid out anew, or wm's scale changed (177-APP-0094): a desk of the new generation (or none, or the
        // same at another scale), the grid, the windows and the background over it, everything drawn again.
        if core::mem::take(&mut rebuild) {
            keyboard_size = None;
            let now_desk = desk_now();
            let lends = now_desk.as_ref().is_some_and(|d| (phone || backdrop.config.desk.lends(d.screens.len())) && refused != Some(d.generation));
            let same = lends && lent.as_ref().is_some_and(|l| now_desk.as_ref().is_some_and(|d| d.generation == l.generation));
            if !same {
                let was_taken = lent.as_ref().is_some_and(|l| l.taken);
                drop(lent.take()); // its memory before the next's
                lent = if lends { now_desk.as_ref().and_then(Lent::new) } else { None };
                if lent.is_none() && was_taken { let _ = mind::idl::wire::with_timeout(DESK_MS, || display::desk_gone(DISPLAY)); }
                mind::println!("[WM] {}", desk_said(now_desk.as_ref(), lent.as_ref(), backdrop.config.desk));
            }
            seen = now_desk;
            let size = (screen.width, screen.height);
            screen = lent.as_ref().map_or(own, Lent::screen);
            row_pixels = lent.as_ref().map_or(own_rows, Lent::pixels);
            pixels = lent.as_ref().map_or((own.width, own.height), |l| { let f = l.first(); (f.2, f.3) });
            let wanted = wm::scale::resolve(backdrop.config.scale, pixels);
            if let Some(grid) = Terminal::scaled(screen, wm::scale::cell(wanted)) {
                let changed_scale = wanted != scale;
                (scale, cell, term) = (wanted, wm::scale::cell(wanted), grid);
                if let Some((_, gx, gy)) = term.screen() { (x0, y0) = (gx, gy); }
                if phone && !same {
                    board = poco_panel::margins(true, (info.width, info.height));
                    margin_retry.begin(mind::time::uptime_ms(), board.is_none());
                }
                manager.wm.safe = backdrop.config.safe_edges(phone_status::margins(phone, pixels, board));
                manager.wm.relayout(layout_of(lent.as_ref(), &term, cell, (x0, y0)), scale);
                manager.wm.set_screens(lent.as_ref().map_or_else(Vec::new, Lent::named));
                manager.set_desk(named_screens(lent.as_ref(), seen.as_ref(), (own.width, own.height)), seen.as_ref().map_or(0, |d| d.generation));
                manager.wm.pixels = pixels;
                // The background over the new desk, or at the new scale.
                if (screen.width, screen.height) != size {
                    let problem = backdrop.turn((screen.width, screen.height), &mut |file| read_file(file, 32 << 20));
                    if let Some(problem) = problem { mind::println!("[WM] {}", problem); manager.wm.notice = Some(problem); }
                }
                backdrop.area = lent.as_ref().map(Lent::first);
                backdrop.zoom = scale as usize;
                if let Some(problem) = place_reef(&mut backdrop, &term, cell) { mind::println!("[WM] {}", problem); manager.wm.notice = Some(problem); }
                manager.wm.desk.background = backdrop.shown();
                (shown_background, shown_pointer) = (Vec::new(), None);
                reef_shown.forget();
                (px, py) = middle(lent.as_ref(), &screen);
                screen.clear(0);
                last_keys = None;
                (next_pattern, next_info) = (0, 0);
                damage = Damage::new(lent.as_ref().map_or(&[][..], |l| &l.screens[..]));
                (last_cells, last_cursor) = (Vec::new(), None);
                // The frames' new places, logged before the scale's line, which a reader of the log waits for.
                mind::println!("[WM] {}", manager.wm.status());
                if changed_scale {
                    mind::println!("[WM] SCALE {}%{}: CELLS OF {}X{} PIXELS, {}X{} OF THEM", scale, if backdrop.config.scale.is_none() { " (AUTO)" } else { "" }, cell.0, cell.1, term.cols(), term.rows());
                }
                relayout = true;
            }
        }
        if core::mem::take(&mut calibrate) {
            if seen.as_ref().is_some_and(|d| d.screens.len() != 1) {
                manager.wm.notice = Some("Panel grid needs one screen".into());
                relayout = true;
            } else {
                manager.wm.hide_keyboard();
                check_panel(&screen, &mut lent, &mut damage, &mut held, buttons != 0);
                // The next layout must repaint every cell, the pointer and the aquarium, including the gutters.
                buttons = 0;
                (shown_pointer, shown_background) = (None, Vec::new());
                screen.clear(0);
                last_keys = None;
                term.invalidate();
                rebuild = true;
                last_pattern = mind::time::uptime_ms();
                continue;
            }
        }
        let use_keyboard = cfg!(feature = "touch-test") && !manager.wm.touch
            && seen.as_ref().is_none_or(|d| d.screens.len() == 1);
        if !use_keyboard && keyboard_size.take().is_some() { keyboard.dismiss(); }
        if use_keyboard && keyboard_size != Some((pixels,cell)) {
            let edges = match manager.wm.safe {
                Some(edges) => edges,
                _ if pixels.0 < pixels.1 => [80,0,80,0,40],
                _ => [0,80,0,80,40],
            };
            keyboard.resize(phone_keys::Layout::new(term.cols(), term.rows(), cell, edges));
            keyboard_size = Some((pixels,cell));
        }
        if let Some(clip) = clip {
            let front = if matches!(manager.wm.mode, Mode::Normal) { manager.wm.desk.focused().map_or(0, |w| w.owner) } else { 0 };
            if clip_front != Some(front) && mind::clipboard::front(clip, front).is_ok() { clip_front = Some(front); }
        }
        // A finger held still in the launcher or on a shortcut becomes a hold (100005-APP-0197, 100005-APP-0203).
        manager.wm.now = mind::time::uptime_ms();
        if manager.wm.tick() { relayout = true; }
        let reading = mind::time::monotonic_ns();
        // Input read between the last frame's bands first, in its order, then what came since (205-APP-0193).
        let mut events = core::mem::take(&mut held.counted);
        let waited_held = held.since.take().map_or(0, |t| reading.saturating_sub(t));
        loop {
            let (input, pixel) = match held.pop() {
                Some(kept) => kept,
                None => match mind::input::read_input() { Some(input) => { events = events.saturating_add(1); (input, mind::input::pointer_pixel()) } None => break },
            };
            (busy, input_ms) = (true, mind::time::uptime_ms());
            let mut virtual_key = false;
            let input = if let (true, Input::Pointer(p)) = (use_keyboard, input) {
                let target = phone_keys::Target::of(&manager.wm);
                let tap = keyboard.touch(p, target);
                if tap != phone_keys::Tap::Pass { relayout = true; }
                match tap {
                    phone_keys::Tap::Pass => input,
                    phone_keys::Tap::Eat => continue,
                    phone_keys::Tap::Show => {
                        // With no application yet, start the empty Run line but never submit it.
                        if target == phone_keys::Target::Empty {
                            manager.wm.key(Key(mind::keys::event(KEY_CHAR, 'r' as u32, MOD_ALT)));
                        }
                        mind::println!("[WM] TOUCH KEYBOARD OPEN");
                        continue;
                    }
                    phone_keys::Tap::Hide => {
                        mind::println!("[WM] TOUCH KEYBOARD HIDDEN");
                        continue;
                    }
                    phone_keys::Tap::Type(key) => {
                        virtual_key = true;
                        Input::Key(key)
                    }
                }
            } else { input };
            // A move alone may be drawn alone (215-PRT-0018); anything else lays the desk out again.
            let moving = matches!(input, Input::Pointer(p) if p.buttons == buttons && p.wheel == 0 && p.across == 0);
            if !moving { relayout = true; }
            let was = manager.wm.pointer;
            let action = match input {
                Input::Key(event) => {
                    let word = event.to_word();
                    match Key::from_event(word) {
                        Some(key) => { manager.wm.notice = None; manager.wm.key(key) }
                        // Releases go to the window in front; modifiers are given to it below, as they are held.
                        None => { if matches!(manager.wm.mode, Mode::Normal) && !mind::keys::is_modifier(event.key) { manager.forward(word); } continue; }
                    }
                }
                Input::Pointer(mut p) => {
                    // Screens of different sizes leave parts of the desk on none: a move that ends there is put back on
                    // the nearest pixel of a screen (177-APP-0094, 177-KRN-0347).
                    let off = lent.as_ref().filter(|l| l.screens.len() > 1).zip(mind::input::pointer_pixel());
                    let put = off.and_then(|(l, (gx, gy))| wm::screens::put_back(&placed_of(l, (x0, y0)), gx, gy));
                    if let Some((gx, gy)) = put {
                        mind::input::pointer_to(gx, gy);
                        (p.x, p.y) = mind::input::pointer_cell().unwrap_or((p.x, p.y));
                    }
                    // Where it was put back, or the pixel as this event left it: one kept between bands was read before
                    // the newer ones (205-KRN-0394).
                    if let Some((gx, gy)) = put.or(pixel) { (px, py) = (x0 + gx, y0 + gy); }
                    manager.wm.now = mind::time::uptime_ms(); // for a double click on a title (211-APP-0046)
                    let had = manager.wm.finger_down();
                    let action = manager.wm.pointer_scroll(p.x, p.y, p.buttons, p.wheel, p.across);
                    if !had && manager.wm.finger_down() { finger_px = (px, py); }
                    action
                }
            };
            // Keys, clicks and the wheel are logged; moves of the mouse are not (a drag is logged when it ends).
            let log = match input {
                Input::Key(_) => !virtual_key,
                Input::Pointer(p) => p.buttons != buttons || p.wheel != 0 || p.across != 0 || !matches!(action, Action::Redraw | Action::Pointer { .. }),
            };
            buttons = if let Input::Pointer(p) = input { p.buttons } else { buttons };
            if moving && !(matches!(action, Action::Redraw) && manager.wm.moved_alone(was)) { relayout = true; }
            // A line entered in the Run window, kept for the next wm too (000-APP-0154).
            if manager.wm.runs_changed {
                manager.wm.runs_changed = false;
                let text = wm::desk::runs_text(&manager.wm.runs);
                let kept = mind::fs::File::create(wm::desk::RUNS_FILE).and_then(|mut file| file.write_at(0, text.as_bytes())).is_ok_and(|n| n == text.len());
                mind::println!("[WM] RUN HISTORY: {} LINES{}", manager.wm.runs.len(), if kept { " KEPT IN data/wm-run.txt" } else { ", NOT KEPT: data/wm-run.txt CANNOT BE WRITTEN" });
            }
            // A key of the on-screen keyboard (100005-APP-0197) goes where a keyboard's would: to wm's dialog, or to the
            // window in front.
            let (action, typed) = match action {
                Action::Typed(word) => { manager.wm.notice = None; (Key::from_event(word).map_or(Action::Redraw, |key| manager.wm.key(key)), Some(word)) }
                action => (action, None),
            };
            // A finger given late in touch mode (100005-APP-0197 item 4): its window's events first, where it came down.
            for owed in core::mem::take(&mut manager.wm.owed) {
                if let Action::Pointer { id, x, y, buttons, wheel, across } = owed { to_program(&manager, lent.as_ref(), (own.width, own.height), finger_px, (x0, y0), cell, (id, x, y, buttons, wheel, across), true); }
            }
            match action {
                Action::Forward => match (input, typed) {
                    (_, Some(word)) => manager.forward(word),
                    (Input::Key(event), None) => {
                        manager.forward(event.to_word());
                        if virtual_key { manager.forward(mind::input::KeyEvent { pressed: false, ..event }.to_word()); }
                    }
                    _ => {}
                },
                Action::Typed(_) => {}
                Action::Redraw => {}
                Action::Close(id) => manager.close(id),
                Action::Run(command) if command == menu::SHELL && holds(SLOT_SHELL) => {
                    // The shell opens another window of its own each time (211-APP-0044, shell.wit 1.8, 000-APP-0097);
                    // it may be busy with a command for a while.
                    let answer = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::new_window(Endpoint(SLOT_SHELL)));
                    let text = match answer {
                        Ok(Ok(id)) => { shell_window = Some(id); format!("The shell's window ({})", id) }
                        Ok(Err(mind::idl::shell::Error::Busy)) => String::from("The shell has 32 windows open: close one to open another"),
                        Ok(Err(mind::idl::shell::Error::NoMemory)) => String::from("The shell has no memory for another window: close one"),
                        Ok(Err(error)) => format!("The shell could not open its window: {:?}", error),
                        Err(error) => shell_failed("No shell window", "new-window", "1.8", SHELL_MS, error) + " (Ctrl+Alt+F5 opens one too)",
                    };
                    mind::println!("[WM] SHELL WINDOW: {}", text);
                    manager.wm.notice = Some(text);
                    last_sync = 0;
                }
                Action::Run(command) => {
                    if let Some(text) = through_shell(&command) { manager.wm.notice = Some(text); } else {
                        let result = launch(&command, manager.wm.desk.focus());
                        if let Err(error) = &result { mind::println!("[WM] {}", error); }
                        if let Ok(Started { pid, window: Some(id), .. }) = &result { manager.recordings.push((*id, *pid, mind::time::uptime_ms() + recording_ms(&command))); }
                        manager.wm.notice = Some(result.map_or_else(|e| e, |s| s.message));
                    }
                    last_sync = 0;
                }
                Action::HubWindow => {
                    // The shell starts it in its window, which lends improve the network that wm does not hold.
                    let said = wm::waiting::said(&manager.wm.hub);
                    let text = if !holds(SLOT_SHELL) { said } else {
                        match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::hub_window(Endpoint(SLOT_SHELL))) {
                            Ok(Ok(())) => String::from("MIND Hub's window: started in the shell's window"),
                            Ok(Err(mind::idl::shell::Error::Busy)) => format!("The shell's window runs a program: {said}"),
                            Ok(Err(error)) => format!("MIND Hub's window not started ({error:?}): {said}"),
                            Err(_) => format!("The shell does not answer: {said}"),
                        }
                    };
                    mind::println!("[WM] HUB WINDOW: {}", text);
                    manager.wm.notice = Some(text);
                }
                Action::Detach => {
                    // The screens show the first again at once (177-APP-0094); the compositor would at wm's end too.
                    if lent.as_ref().is_some_and(|l| l.taken) { let _ = mind::idl::wire::with_timeout(DESK_MS, || display::desk_gone(DISPLAY)); }
                    let _ = api::detach(BROKER);
                    mind::println!("[WM] DETACHED: {} WINDOWS KEPT", manager.lives.len());
                    mind::println!("[WM] DONE");
                    return;
                }
                Action::CloseAll => if manager.close_all() {
                    if lent.as_ref().is_some_and(|l| l.taken) { let _ = mind::idl::wire::with_timeout(DESK_MS, || display::desk_gone(DISPLAY)); }
                    mind::println!("[WM] DONE");
                    return;
                }
                Action::SetClock { date, seconds } => {
                    // The shell sets the clock at once for wm, which it started (000-APP-0060): no question, no window
                    // of its own; Settings stay open and show the clock as it now is.
                    let (y, mo, d) = mind::rtc::civil_from_days(date);
                    let when = format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, mo, d, seconds / 3600, seconds / 60 % 60, seconds % 60);
                    let text = if !holds(SLOT_SHELL) { String::from("Setting the clock needs the shell's commands, which wm does not hold") } else {
                        match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::set_clock(Endpoint(SLOT_SHELL), date, seconds)) {
                            Ok(Ok(())) => format!("The clock is set to {}", when),
                            Ok(Err(mind::idl::shell::Error::Invalid)) => format!("The clock does not take {}", when),
                            Ok(Err(mind::idl::shell::Error::Unavailable)) => String::from("The clock is not set: the RTC service does not answer"),
                            Ok(Err(error)) => format!("The clock is not set ({:?})", error),
                            Err(error) => shell_failed("The clock is not set", "set-clock", "1.2", SETTING_MS, error),
                        }
                    };
                    mind::println!("[WM] SET CLOCK {}: {}", when, text);
                    // The background reads the RTC anew for a while, and the page at once.
                    fresh_clock = mind::time::uptime_ms() + FRESH_MS;
                    if let Mode::Settings(settings) = &mut manager.wm.mode {
                        show_clock(settings);
                        settings.message = Some(text.clone());
                    }
                    manager.wm.notice = Some(text);
                    last_sync = 0;
                }
                Action::SetKeymap { layout, switch } => {
                    // The keyboard through the shell, at once as the clock (shell.wit 1.10, 000-APP-0048).
                    use mind::idl::shell::{Keymap, KeyboardLayout, LayoutSwitch};
                    let wanted = Keymap {
                        layout: if layout == 1 { KeyboardLayout::Ru } else { KeyboardLayout::Us },
                        switch: [LayoutSwitch::CtrlOrAltShift, LayoutSwitch::CtrlShift, LayoutSwitch::AltShift, LayoutSwitch::CapsLock, LayoutSwitch::None][switch.min(4)],
                    };
                    let name = format!("{}, switch {}", wm::settings::LAYOUTS[layout.min(1)], wm::settings::SWITCHES[switch.min(4)]);
                    let (text, now) = if !holds(SLOT_SHELL) { (String::from("Setting the keyboard needs the shell's commands, which wm does not hold"), None) } else {
                        match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::set_keymap(Endpoint(SLOT_SHELL), &wanted)) {
                            Ok(Ok(())) => (format!("The keyboard: {}", name), Some((layout, switch))),
                            Ok(Err(error)) => (format!("The keyboard is not set ({:?})", error), None),
                            Err(error) => (shell_failed("The keyboard is not set", "set-keymap", "1.10", SETTING_MS, error), None),
                        }
                    };
                    mind::println!("[WM] SET KEYBOARD {}: {}", name, text);
                    if let Mode::Settings(settings) = &mut manager.wm.mode {
                        if now.is_some() { settings.keymap = now; }
                        settings.message = Some(text.clone());
                    }
                    manager.wm.notice = Some(text);
                }
                Action::Level(line) => {
                    // The sound page's levels through the shell's `volume` and `mic` (000-APP-0076, 000-APP-0077): taken at
                    // once, they change no authority; the shell keeps them in data/sound.conf.
                    let text = if !holds(SLOT_SHELL) { String::from("Setting the levels needs the shell's commands, which wm does not hold") }
                        else { shell_line(&line).unwrap_or_else(|why| why) };
                    mind::println!("[WM] SOUND PAGE {}: {}", line, text);
                    // A test tone at the new volume (000-APP-0076), through wm's own client, which only plays.
                    if (line.starts_with("volume ") && line != "volume mute") && text.starts_with("VOLUME ") && mind::audio::tone(TONE_HZ, TONE_MS).is_ok() {
                        mind::println!("[WM] SOUND PAGE TONE {} HZ, {} MS", TONE_HZ, TONE_MS);
                    }
                    if let Mode::Settings(settings) = &mut manager.wm.mode {
                        show_sound(settings);
                        settings.message = Some(text.clone());
                    }
                    manager.wm.notice = Some(text);
                }
                Action::Screen(line) => {
                    // A line of the screen page for the shell. A screen's place (177-APP-0094): `screen place`, taken at
                    // once as it changes no authority, gives it to the compositor and keeps it in data/displays.txt; the
                    // screens are read again at once, the desk laid out anew from them. The first screen's mode
                    // (000-APP-0111): `screen mode`, taken at once from the window manager the shell started, keeps it
                    // there for the loader at the next start; the page shows what the file asks for now.
                    let text = if !holds(SLOT_SHELL) { String::from("The screen page needs the shell's commands, which wm does not hold") }
                        else { shell_line(&line).unwrap_or_else(|why| why) };
                    mind::println!("[WM] SCREEN PAGE {}: {}", line, text);
                    manager.wm.modes = screen_modes(info);
                    if let Mode::Settings(settings) = &mut manager.wm.mode { (settings.message, settings.modes) = (Some(text.clone()), manager.wm.modes.clone()); }
                    manager.wm.notice = Some(text);
                    next_screens = 0;
                }
                Action::SetHostname(name) => {
                    // The machine's name through the shell, at once as the clock (shell.wit 1.11, 000-APP-0123); the shell
                    // checks it is a name and keeps it in data/machine/name.
                    let text = if !holds(SLOT_SHELL) { String::from("Setting the name needs the shell's commands, which wm does not hold") } else {
                        match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::set_hostname(Endpoint(SLOT_SHELL), &name)) {
                            Ok(Ok(())) => format!("The machine's name is {} now, kept in data/machine/name", name.to_ascii_lowercase()),
                            Ok(Err(mind::idl::shell::Error::Invalid)) => format!("{} is not a name: 1 to 63 of a-z 0-9 -, neither first nor last a hyphen", name),
                            Ok(Err(error)) => format!("The name is not set ({:?})", error),
                            Err(error) => shell_failed("The name is not set", "set-hostname", "1.11", SETTING_MS, error),
                        }
                    };
                    mind::println!("[WM] SET HOSTNAME {}: {}", name, text);
                    if let Mode::Settings(settings) = &mut manager.wm.mode {
                        settings.machine = machine_name();
                        settings.message = Some(text.clone());
                    }
                    manager.wm.notice = Some(text);
                }
                Action::SetZone { west, minutes } => {
                    // The zone through the shell, at once as the clock (shell.wit 1.9, 000-APP-0099); every clock shows it
                    // from its next reading of the RTC, this page and the background at once.
                    let zone = wm::settings::zone_name(if west { -(minutes as i32) } else { minutes as i32 });
                    let text = if !holds(SLOT_SHELL) { String::from("Setting the zone needs the shell's commands, which wm does not hold") } else {
                        match mind::idl::wire::with_timeout(SETTING_MS, || mind::idl::shell::set_zone(Endpoint(SLOT_SHELL), west, minutes)) {
                            Ok(Ok(())) => format!("The clocks show {} now, kept in data/clock.conf", zone),
                            Ok(Err(mind::idl::shell::Error::Invalid)) => format!("The clock does not take {}", zone),
                            Ok(Err(error)) => format!("The zone is not set ({:?})", error),
                            Err(error) => shell_failed("The zone is not set", "set-zone", "1.9", SETTING_MS, error),
                        }
                    };
                    mind::println!("[WM] SET ZONE {}: {}", zone, text);
                    fresh_clock = mind::time::uptime_ms() + FRESH_MS;
                    clock = mind::rtc::Clock::new();
                    if let Mode::Settings(settings) = &mut manager.wm.mode {
                        show_clock(settings);
                        settings.message = Some(text.clone());
                    }
                    manager.wm.notice = Some(text);
                    last_sync = 0;
                }
                Action::Pinned(config, line) => {
                    // The desk's shortcuts (100005-APP-0203): kept with the owner's other settings, else for this session.
                    let saved = run.is_none() && save(&config);
                    backdrop.config.shortcuts = config.shortcuts.clone();
                    mind::println!("[WM] SHORTCUTS {}{}", wm::shortcuts::format(&config.shortcuts), if saved { "; SAVED" } else { "; NOT SAVED" });
                    manager.wm.notice = Some(wm::shortcuts::said(&line, saved, &mut pins_warned));
                }
                Action::Settings(config) => {
                    // Settings changed the background (000-APP-0048): used at once and kept in data/wm.conf; a run of
                    // `wm reef` writes nothing there (000-APP-0180).
                    let saved = run.is_none() && save(&config);
                    let (pointer_before, desk_before, desktop_before) = ((backdrop.config.pointer, backdrop.config.pointer_colour), backdrop.config.desk, backdrop.config.desktop);
                    let problem = backdrop.change(config, &mut |file| read_file(file, 32 << 20));
                    reef_line(&mut backdrop);
                    fish_lines(&mut backdrop, &mut manager.wm);
                    manager.wm.background = backdrop.config.clone();
                    manager.wm.desk.background = backdrop.shown();
                    // Touch mode turned on or off by Settings' screen page (100005-APP-0197).
                    if wm::launcher::touch_on(backdrop.config.touch, manager.wm.native) != manager.wm.touch { manager.wm.touch = touch_line(&backdrop.config, manager.wm.native); manager.wm.sync_keyboard(); }
                    // The safe area turned on or off by Settings' screen page (100005-APP-0198): the screens laid out again.
                    manager.wm.set_safe(backdrop.config.safe_edges(phone_status::margins(phone, pixels, board)));
                    keyboard_size = None;
                    (next_pattern, next_info) = (0, 0);
                    mind::println!("[WM] SETTINGS {}{}", backdrop.config.format().lines().filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("; "), if saved { "; SAVED" } else { "; NOT SAVED" });
                    // A picture wm could not show, from the file's row: Settings, still open, offer the choice of another
                    // (the maintainer, 2026-10-30).
                    if let (Some(why), Mode::Settings(settings)) = (&problem, &mut manager.wm.mode) { settings.not_shown(why.clone()); }
                    manager.wm.notice = Some(problem.unwrap_or_else(|| String::from(if saved { "Settings: the background is kept in data/wm.conf" } else { "Settings: the background could not be written to data/wm.conf" })));
                    // A new size or colour of the pointer (000-APP-0061): drawn so from the next frame.
                    if (backdrop.config.pointer, backdrop.config.pointer_colour) != pointer_before {
                        mind::println!("{}", pointer_line(&backdrop.config, scale));
                        let colour = wm::pointer::COLOURS.get(backdrop.config.pointer_colour).map_or("white", |c| c.0);
                        manager.wm.notice = Some(format!("Settings: the pointer is {}% and {}, kept in data/wm.conf", wm::pointer::percent(backdrop.config.pointer, scale), colour));
                    }
                    // A new scale (000-APP-0061): the grid is made anew at its cells before the next frame (the `rebuild`
                    // above), the frames keeping their share of each screen, and everything is drawn again.
                    let wanted = wm::scale::resolve(backdrop.config.scale, pixels);
                    if wanted != scale {
                        rebuild = true;
                        manager.wm.notice = Some(format!("Settings: the scale is {}%{}, kept in data/wm.conf", wanted, if backdrop.config.scale.is_none() { " (auto)" } else { "" }));
                    }
                    // wm at each boot or not (000-APP-0178): the shell reads it at its next start.
                    if backdrop.config.desktop != desktop_before {
                        let what = if backdrop.config.desktop { "the shell starts wm at each boot, after autorun.msh" } else { "each boot ends at the shell's prompt" };
                        manager.wm.notice = Some(format!("Settings: {}, {}", what, if saved { "kept in data/wm.conf" } else { "but data/wm.conf could not be written" }));
                    }
                    // Another `desk` in wm.conf (177-APP-0094): the screens laid out again.
                    if backdrop.config.desk != desk_before { rebuild = true; }
                    if run.is_some() && manager.wm.notice.as_deref().is_some_and(|n| n.contains("data/wm.conf")) {
                        manager.wm.notice = Some(String::from("Settings: used for this run alone, no file written"));
                    }
                }
                Action::Pointer { id, x, y, buttons, wheel, across } => to_program(&manager, lent.as_ref(), (own.width, own.height), (px, py), (x0, y0), cell, (id, x, y, buttons, wheel, across), log),
            }
            if use_keyboard && keyboard.open && matches!(phone_keys::Target::of(&manager.wm), phone_keys::Target::Empty) {
                keyboard.dismiss();
            }
            if log { mind::println!("[WM] {}", manager.wm.status()); }
        }
        // The menu's programs, while nothing else happens and not until input has been quiet a while: the loader may be
        // reading a program's file, 0.1 s in QEMU, and the next input waits behind it (205-APP-0193). Read while the menu
        // or the touch launcher is open too, and shown there if that moves no entry (100005-APP-0382), else once it closes.
        if !busy && mind::time::uptime_ms().saturating_sub(input_ms) >= CATALOGUE_QUIET_MS {
            if let Some(p) = programs.as_mut() {
                if p.read || p.step() {
                    p.read = true;
                    let mut items = menu::catalogue(&p.found);
                    if holds(SLOT_SHELL) { items = menu::with_shell(items); }
                    items = menu::with_backgrounds(items);
                    if manager.wm.programs_read(&items) {
                        mind::println!("[WM] PROGRAMS: {} IN {} CATEGORIES IN {} MS", p.found.len(), items.len(), mind::time::uptime_ms() - p.since);
                        programs = None;
                        relayout = true;
                    }
                }
            }
        }
        let waiting = stamps.waiting(reading).max(waited_held);
        stamps.read(mind::time::monotonic_ns());
        manager.modifiers(mind::input::modifiers());
        // A move alone drawn at once, before the rest of the pass and the background's frame (205-APP-0193).
        let mut shown_at = None;
        if !relayout && !rebuild && manager.wm.pointer.is_some() {
            let began = mind::time::monotonic_ns();
            if move_pointer(&screen, &mut shown_pointer, &mut under, (px, py), backdrop.config.pointer_colour, &mut damage) {
                present(&mut lent, &mut damage, &mut rebuild, &mut refused);
                let ended = mind::time::monotonic_ns();
                moves.add(true, ended.saturating_sub(began));
                shown_at = Some((began, ended));
            }
        }
        let now = mind::time::uptime_ms();
        if now - last_sync >= SYNC_MS { last_sync = now; if manager.sync() { relayout = true; mind::println!("[WM] {}", manager.wm.status()); } }
        // A screen offered, gone or placed anew (177-APP-0094): the desk laid out again at the next frame.
        if now >= next_screens && holds(SLOT_DISPLAY) {
            next_screens = now + SCREENS_MS;
            match desk_now() {
                Some(d) => if seen.as_ref().map(|s| s.generation) != Some(d.generation) { mind::println!("[WM] DESK: THE SCREENS CHANGED, GENERATION {}", d.generation); rebuild = true; },
                // No answer: not asked again for a while, so that the frames do not wait for it.
                None => next_screens = now + if phone { LEND_MS } else { SCREENS_QUIET_MS },
            }
        }
        if phone && !rebuild && !sleep.held() {
            if let Some(edges) = margin_retry.poll(now, || poco_panel::margins(true, (info.width, info.height))) {
                board = Some(edges);
                manager.wm.set_safe(backdrop.config.safe_edges(board));
                keyboard_size = None;
                relayout = true;
            }
        }
        if let Some(id) = shell_window.filter(|&id| manager.wm.desk.get(id).is_some()) {
            manager.wm.desk.raise(id);
            shell_window = None;
            relayout = true;
            mind::println!("[WM] {}", manager.wm.status());
        }
        let answered = manager.answers();
        if answered { relayout = true; mind::println!("[WM] {}", manager.wm.status()); }
        if manager.leaves() {
            manager.close_all();
            if lent.as_ref().is_some_and(|l| l.taken) { let _ = mind::idl::wire::with_timeout(DESK_MS, || display::desk_gone(DISPLAY)); }
            mind::println!("[WM] DONE");
            return;
        }
        let (changed, mut pixels) = manager.follow();
        // What wm answered a program's ask for a whole screen (100005-APP-0213), in its header's copy of the grant.
        for news in core::mem::take(&mut manager.wm.whole_news) { mind::println!("[WM] {}", news); manager.tell(news); }
        if !manager.wm.desk.take_changed().is_empty() { relayout = true; }
        // The battery for the top bar and the background (211-APP-0070).
        if has_battery && now >= next_battery && !(phone && sleep.held()) {
            next_battery = now + if phone && manager.wm.battery.is_some_and(|b| b.percent <= 10) { 1000 } else { BATTERY_MS };
            let read = if phone {
                mind::idl::wire::with_timeout(220, || battery(None, true))
            } else { battery(manager.wm.battery, false) };
            if read != manager.wm.battery {
                manager.wm.battery = read;
                if phone { phone_info.battery = read.map(|b| b.percent); }
                relayout = true;
            }
        }
        // MIND Hub's requests that wait for the user, as improve keeps them (100003-APP-0153).
        if now >= next_hub {
            next_hub = now + HUB_MS;
            let read = hub_waiting();
            if read != manager.wm.hub {
                mind::println!("[WM] HUB: REQUESTS THAT WAIT FOR THE USER: {}", read.len());
                manager.wm.hub = read;
                relayout = true;
            }
        }
        // The background: the pattern on as its speed asks, the time and the CPU load once a second; drawn again when
        // either came.
        let mut background_moved = false;
        let mut frame_began = None; // when this loop began a frame of the background, for its frame time
        // Settings' date page shows the clock each second (000-APP-0055).
        if let Mode::Settings(settings) = &mut manager.wm.mode {
            // The keyboard page, once shown, reads the layout and its switch from the shell (shell.wit 1.10).
            if settings.page == wm::settings::KEYBOARD && settings.keymap.is_none() && holds(SLOT_SHELL) && !keymap_asked {
                keymap_asked = true;
                if let Ok(Ok(k)) = mind::idl::wire::with_timeout(SHELL_MS, || mind::idl::shell::keymap(Endpoint(SLOT_SHELL))) {
                    settings.keymap = Some((k.layout as usize, k.switch as usize));
                    relayout = true;
                }
            }
            // The sound page's levels as the shell says them, read every 2 s (000-APP-0076, 000-APP-0077).
            if settings.page == wm::settings::SOUND && now >= next_sound {
                next_sound = now + COUNTRY_MS;
                if show_sound(settings) { relayout = true; }
            }
            // Its microphone's meter, recorded through wm's own client only while the page shows it (000-APP-0077,
            // MC-11.4); another program's recording is waited for.
            if settings.page == wm::settings::SOUND {
                if mic_meter.is_none() && now >= next_meter {
                    next_meter = now + COUNTRY_MS;
                    let note = match meter::Meter::start() {
                        Ok(m) => { mic_meter = Some(m); mind::println!("[WM] SOUND PAGE METER STARTED: {}", wm::settings::METER_NOTE); String::from("Microphone: listening...") }
                        Err(why) => { if settings.meter.as_deref() != Some(why.as_str()) { mind::println!("[WM] SOUND PAGE METER: {}", why); } why }
                    };
                    if settings.meter.as_deref() != Some(note.as_str()) { settings.meter = Some(note); relayout = true; }
                }
                if let Some((peak, rms, floor)) = mic_meter.as_mut().and_then(|m| m.poll()) {
                    let line = wm::settings::meter_line(peak, rms, floor);
                    if !metered { metered = true; mind::println!("[WM] SOUND PAGE {}", line); }
                    settings.meter = Some(line);
                    relayout = true;
                }
            } else if mic_meter.take().is_some() {
                (settings.meter, metered, next_meter) = (None, false, 0);
                mind::println!("[WM] SOUND PAGE METER STOPPED");
            }
            // The network page names the station's country and why it applies (550-APP-0082), read every 2 s.
            if settings.page == wm::settings::NETWORK && now >= next_country {
                next_country = now + COUNTRY_MS;
                if settings.machine.is_none() { settings.machine = machine_name(); relayout = true; }
                let read = wifi_country();
                if read != settings.country {
                    mind::println!("[WM] NETWORK PAGE: {}", wm::settings::country_line(read.as_ref()));
                    settings.country = read;
                    relayout = true;
                }
                // And the proxy-only mode, as the shell's netpolicy says it (104000-APP-0183).
                let said = proxy_mode();
                if said != settings.proxy {
                    mind::println!("[WM] NETWORK PAGE: {}", wm::proxymode::page_line(said.as_deref()));
                    settings.proxy = said;
                    relayout = true;
                }
            }
            if settings.page == wm::settings::DATE && now >= next_clock {
                // The RTC itself, not the background's clock, which reads it once a minute: the shell may just have set it.
                next_clock = now + INFO_MS;
                show_clock(settings);
                relayout = true;
            }
        } else {
            keymap_asked = false;
            next_country = 0;
            next_sound = 0;
            if mic_meter.take().is_some() { mind::println!("[WM] SOUND PAGE METER STOPPED"); }
            (metered, next_meter) = (false, 0);
        }
        // Keep serving the desktop while the POCO panel is dark, including an incoming wake or turn.
        if panel {
            let aquarium = backdrop.scene.is_some();
            let single = seen.as_ref().is_none_or(|d| d.screens.len() == 1);
            let state = sleep.update(now, (aquarium || phone) && single, || {
                mind::idl::wire::with_timeout(60, || display::panel_lit(DISPLAY)).ok()
            });
            #[cfg(feature = "panel-test")]
            if state != panel_sleep::Change::Same {
                if let Some(s) = &backdrop.scene {
                    mind::println!("[WM] PANEL TEST {} {} {} {} {} {} {} {}", sleep.held() as u8, now,
                        s.seed, s.world().steps, s.frames, s.brain.made, s.dropped_ms, s.digest());
                }
            }
            match state {
                panel_sleep::Change::Hold => mind::println!("[WM] AQUARIUM HELD WHILE PANEL OFF AT {} MS", now),
                panel_sleep::Change::Resume => {
                    (last_pattern, next_pattern, next_info) = (now, now + backdrop.interval(), 0);
                    if phone {
                        cpu = None;
                        next_battery = 0;
                        manager.wm.battery = None;
                    }
                    reef_shown.forget();
                    relayout = true;
                    mind::println!("[WM] AQUARIUM RESUMED WITHOUT CATCH-UP AT {} MS", now);
                }
                panel_sleep::Change::Same => {}
            }
        }
        // The reef holds while no cell shows it: no steps, and none to catch up once a cell shows it again (000-APP-0171).
        if backdrop.scene.is_some() && !shown_background.is_empty() && shown_background.iter().all(|&v| v == 0) && now >= next_pattern {
            (last_pattern, next_pattern) = (now, now + backdrop.interval());
        }
        {
            let desk = manager.wm.wallpaper_bounds();
            let area = if manager.wm.desk.screens.screens.len() == 1
                && ((phone && manager.wm.safe.is_some()) || desk != manager.wm.first()) {
                Some(phone_status::wallpaper_area(desk, cell, (x0, y0)))
            } else { lent.as_ref().map(Lent::first) };
            if backdrop.area != area {
                backdrop.area = area;
                next_info = 0;
                relayout = true;
            }
        }
        let strip = board.filter(|&edges| manager.wm.safe == Some(edges) && backdrop.config.safe_insets.is_none()
            && manager.wm.desk.screens.screens.len() == 1)
            .and_then(|edges| phone_status::Strip::fit(manager.wm.pixels, cell, (x0, y0), edges, manager.wm.first()));
        let info_due = now >= next_info && !sleep.held();
        if info_due && (backdrop.shown() || strip.is_some()) {
            let read = Elapsed::start();
            if now < fresh_clock { clock = mind::rtc::Clock::new(); }
            let load = phone_status::load(&mut cpu, cpu_times());
            if backdrop.shown() {
                if let Some(p) = load { backdrop.sample(p); }
            } else { next_info = now + INFO_MS; }
            if strip.is_some() {
                let status = phone_status::Status {
                    minute: clock.seconds_since_midnight().map(|s| s / 60), link: phone_link(),
                    cpu: load, battery: manager.wm.battery.map(|b| b.percent),
                };
                if status != phone_info { phone_info = status; relayout = true; }
            }
            spans.add(Phase::Information, read.elapsed());
        }
        let tick = !sleep.held() && backdrop.shown() && backdrop.ticking() && now >= next_pattern;
        let mut pattern_due = false;
        if tick {
            let simulated = Elapsed::start();
            pattern_due = backdrop.tick(now - last_pattern, || {
                use wm::aquarium::{Reading, Turn};
                let sample = gravity.read(now, || mind::idl::wire::with_timeout(30, || display::gravity(DISPLAY)).ok()?.ok())?;
                let turn = match sample.turn {
                    display::Orientation::Up => Turn::Up, display::Orientation::Right => Turn::Right,
                    display::Orientation::Down => Turn::Down, display::Orientation::Left => Turn::Left,
                };
                let [x, y, z] = [sample.x, sample.y, sample.z].map(|v| v as i16 as i32);
                Some((Reading { x, y, z }, turn, u64::from(sample.age_ms)))
            });
            fish_lines(&mut backdrop, &mut manager.wm);
            spans.add(Phase::Simulation, simulated.elapsed());
            // Keep the frame cadence through short delays and restart it after a missed interval (000-APP-0171).
            let interval = backdrop.interval();
            let next = if backdrop.scene.is_some() && now < next_pattern + interval { next_pattern + interval } else { now + interval };
            (last_pattern, next_pattern) = (now, next);
        }
        if !sleep.held() && backdrop.shown() && (pattern_due || now >= next_info) {
            if now >= next_info {
                let read = Elapsed::start();
                next_info = now + INFO_MS;
                // The whole reef drawn again once a second, so that what another program drew over it lasts a second at
                // most (000-APP-0188).
                reef_shown.forget();
                // The frame pool's free memory (000-APP-0064), without the search for the arena's largest block.
                // The pool's size too, for the memory gauge of the analog face (000-APP-0069).
                // The traffic: every card's frames from the shell, the Wi-Fi station's too (shell.wit 1.7,
                // 000-APP-0096), else the card the shell lent a read-only client of (BADGE_COUNTERS, 000-APP-0049).
                if backdrop.config.net {
                    let mut slow = false;
                    let frames = net_frames(now >= shell_quiet_until, &mut slow);
                    // Only a call that timed out starts the quiet time: a tick that does not ask would make it last for
                    // ever, and the line froze once the shell's window had opened (000-APP-0049).
                    if slow { shell_quiet_until = now + SHELL_QUIET_MS; }
                    match frames {
                        Ok((sent, received, from, cards)) => {
                            let sample = (sent, received, now as u64);
                            // The rate from the source's own last sample: the card client stands in while the shell is busy.
                            let source = NET_SOURCES.iter().position(|s| *s == from).unwrap_or(0);
                            let before = net_samples[source];
                            let line = before.map_or_else(|| String::from("NET IN - OUT -"), |before| wm::background::net_line(before, sample));
                            // The first rate in the log, for the suites: the background's pixels are not text. The shell's when
                            // it gives one, not the card client's that stood in.
                            if before.is_some() && !net_logged && (source == 0 || !holds(SLOT_SHELL)) {
                                net_logged = true;
                                let counted = cards.map_or_else(String::new, |(n, w)| format!(", {} CARDS, {} WI-FI", n, w));
                                mind::println!("[WM] {} ({}{}, THE FIRST RATE)", line, from, counted);
                            }
                            if before.is_some() { if let Some(how) = net_moves.next(&line) { mind::println!("[WM] {} (THE LINE {})", line, how); } }
                            if let Some(before) = before { backdrop.traffic_sample(wm::background::net_rates(before, sample)); }
                            (net_samples[source], net_text) = (Some(sample), Some(line));
                        }
                        Err(NetMissing::Quiet) => {}
                        Err(NetMissing::Why(line)) => {
                            // Each reason once in the log: the background's pixels are not text.
                            if net_why != Some(line) { mind::println!("[WM] {} (THE BACKGROUND'S NET LINE)", line); net_why = Some(line); }
                            (net_samples, net_text) = ([None; 2], Some(String::from(line)));
                            backdrop.traffic.clear(); // no counters: no graph of old ones
                        }
                    }
                }
                if backdrop.config.memory {
                    let pool = mind::idl::sysinfo::pool(Endpoint::SYSINFO).ok().and_then(|r| r.ok());
                    (free, total) = (pool.as_ref().map(|p| p.frames_free), pool.as_ref().map(|p| p.frames));
                }
                spans.add(Phase::Information, read.elapsed());
            }
            let info = Info { seconds: clock.seconds_since_midnight(), date: clock.date(), cpu: &[], free, total, battery: manager.wm.battery, net: net_text.as_deref(), traffic: &[] };
            let drawing = Elapsed::start();
            backdrop.render(&info, &|ch| *mind::font16::glyph(ch));
            spans.add(Phase::Scene, drawing.elapsed());
            background_moved = true;
            frame_began = Some(now);
            // A move that came while the scene was drawn, drawn before its pixels (205-APP-0193).
            Between { held: &mut held, stamps: &mut stamps, latency: &mut latency }
                .poll(&screen, &mut shown_pointer, &mut under, (&mut px, &mut py), (x0, y0), manager.wm.pointer.is_some(), backdrop.config.pointer_colour, &mut damage, &mut lent, &mut rebuild, &mut refused);
        }
        let drawn = Elapsed::start();
        // The composition's time, the expansion's taken out; the cells the expansion drew and kept (000-APP-0188).
        let (mut expanded, mut cells_drawn) = (0u64, (0usize, 0usize));
        if changed || relayout {
            let cell_px = cell;
            let focused_cursor = manager.wm.desk.focus().and_then(|id| manager.live(id)).and_then(|l| l.surface.cursor());
            let owner = {
                let mut grid = term.grid();
                let lives = &manager.lives;
                let mut cell = |id: u32, x: usize, y: usize| lives.iter().find(|l| l.id == id).and_then(|l| l.surface.cell(x, y));
                let (mut owner, cursor) = manager.wm.draw(&mut grid, &DARK, &mut cell, focused_cursor);
                if let Some(strip) = strip { strip.draw_supply(&mut grid, phone_info, manager.wm.battery.is_some_and(|b| b.on_ac)); }
                if use_keyboard {
                    keyboard.draw(&mut grid, &mut owner, cursor, phone_keys::Target::of(&manager.wm));
                }
                // The cells still showing the background after everything was drawn (000-APP-0047).
                let cells: Vec<u8> = if backdrop.shown() {
                    (0..grid.cols * grid.rows).map(|i| {
                        let (x, y) = (i % grid.cols, i / grid.cols);
                        match grid.get(x, y) {
                            BACKGROUND => 100,
                            wm::shortcuts::GLASS if manager.wm.desk.hit(x, y) == wm::desk::Hit::Desktop => backdrop.config.icon_transparency,
                            _ => 0,
                        }
                    }).collect()
                } else { Vec::new() };
                // On a lent desk, the cells that changed since it was last drawn, and the cursor's (177-APP-0094).
                if lent.is_some() {
                    let count = grid.cols * grid.rows;
                    if last_cells.len() != count { damage.all(); last_cells = (0..count).map(|i| grid.get(i % grid.cols, i / grid.cols)).collect(); }
                    for (i, last) in last_cells.iter_mut().enumerate() {
                        let shown = grid.get(i % grid.cols, i / grid.cols);
                        if shown != *last { *last = shown; damage.cell(i, grid.cols, (x0, y0), cell_px); }
                    }
                    if cursor != last_cursor {
                        for (x, y) in [last_cursor, cursor].into_iter().flatten() { damage.cell(y * grid.cols + x, grid.cols, (x0, y0), cell_px); }
                        last_cursor = cursor;
                    }
                }
                drop(grid);
                term.set_cursor(cursor);
                (owner, cells)
            };
            let (owner, cells) = owner;
            let mut touched = Vec::new();
            // The cells under the pointer drawn last time are drawn again (pixel windows: all of them below).
            // `pointer = none` is 0 × 0: no cell under it.
            if let Some((sx, sy, (aw, ah))) = shown_pointer.take().filter(|&(_, _, (aw, ah))| aw > 0 && ah > 0) {
                for cy in (sy.saturating_sub(y0) / cell.1)..=((sy + ah - 1).saturating_sub(y0) / cell.1) { for cx in (sx.saturating_sub(x0) / cell.0)..=((sx + aw - 1).saturating_sub(x0) / cell.0) { term.touch(cx, cy); touched.push(cy * term.cols() + cx); } }
                damage.add((sx, sy, aw, ah));
                relayout = true;
            }
            // A pointer crossing the panel can restore text cells under the last pixel overlay.
            let keys = &manager.wm.keyboard;
            let panel = manager.wm.keyboard_panel();
            let state = panel.map(|p| (p, keys.layer, keys.letters, keys.shift, keys.pressed(), cell, x0, y0));
            if let Some((old, ..)) = last_keys {
                if Some(old) != panel {
                    for y in old.y..old.bottom() { for x in old.x..old.right() { term.touch(x, y); } }
                }
            }
            let redraw_keys = state != last_keys || panel.is_some_and(|p| touched.iter().any(|i| p.contains(i % term.cols(), i / term.cols())));
            last_keys = state;
            term.present();
            let cols = term.cols();
            // The background in the cells that just became the desktop's, those under the pointer, or all when it moved.
            if !cells.is_empty() {
                // A cell that showed something else (a window, the pointer, the screen drawn from nothing) is drawn whole.
                for (i, &now_shown) in cells.iter().enumerate() { if now_shown == 0 || shown_background.get(i) != Some(&now_shown) { reef_shown.stale(i); } }
                for &i in &touched { reef_shown.stale(i); }
                let fresh = |i: &usize| cells[*i] != 0 && (background_moved || shown_background.get(*i) != Some(&cells[*i]) || touched.contains(i));
                let expanding = Elapsed::start();
                cells_drawn = paint(&screen, &row_pixels, (x0, y0), cell, cols, &cells, (0..cells.len()).filter(fresh), &backdrop, &mut damage, &mut reef_shown);
                expanded = expanding.elapsed();
                if cells_drawn == (0, 0) { frame_began = None; }
            } else { frame_began = None; }
            shown_background = cells;
            if relayout { pixels = manager.wm.desk.windows.iter().filter(|w| w.content == Content::Pixels).map(|w| w.id).collect(); }
            let whole = manager.wm.whole();
            for id in pixels {
                let (Some(index), Some(live)) = (manager.wm.desk.index(id), manager.live(id)) else { continue };
                if let Some(r) = whole.filter(|w| w.0 == id).and_then(|(_, s)| raster_at(lent.as_ref(), (own.width, own.height), s)) {
                    blit_whole(&screen, r, &live.surface);
                    damage.add(r);
                    // Counted only for a frame not handed on yet: a redraw of the same frame (the pointer moved) is not one.
                    if manager.raster(id).is_some() && live.changes != live.handed { handed = Some((id, live.changes)); }
                    continue;
                }
                let inner = manager.wm.desk.content(id);
                blit(&screen, (x0, y0), cell, &owner, cols, index, inner, &live.surface);
                damage.add((x0 + inner.x * cell.0, y0 + inner.y * cell.1, inner.w * cell.0, inner.h * cell.1));
            }
            if let Some(p) = panel.filter(|_| redraw_keys) {
                touch_keys::paint(&screen, keys, p, (x0, y0), cell);
                damage.add((x0 + p.x * cell.0, y0 + p.y * cell.1, p.w * cell.0, p.h * cell.1));
            }
            if manager.wm.pointer.is_some() {
                let size = wm::pointer::size(wm::pointer::percent(backdrop.config.pointer, scale));
                under = save_under(&screen, px, py, size);
                draw_pointer(&screen, px, py, size, backdrop.config.pointer_colour);
                damage.add((px, py, size.0, size.1));
                shown_pointer = Some((px, py, size));
            }
            if busy { moves.add(false, drawn.elapsed()); }
        } else {
            // Nothing else changed: the background's cells and the pointer over them again; or the pointer alone, the
            // pixels it covered put back (215-PRT-0018).
            let visible = manager.wm.pointer.is_some();
            let colour = backdrop.config.pointer_colour;
            if visible && move_pointer(&screen, &mut shown_pointer, &mut under, (px, py), colour, &mut damage) { moves.add(true, drawn.elapsed()); }
            let repainted = background_moved && !shown_background.is_empty();
            if repainted {
                // In bands of rows, the input read between them and a move drawn at once (205-APP-0193); the pointer
                // taken off only while a band under it is drawn.
                let expanding = Elapsed::start();
                let (cols, count) = (term.cols(), shown_background.len());
                let mut between = Between { held: &mut held, stamps: &mut stamps, latency: &mut latency };
                wm::bands::in_bands(count / cols.max(1), |step| match step {
                    wm::bands::Step::Between => between.poll(&screen, &mut shown_pointer, &mut under, (&mut px, &mut py), (x0, y0), visible, colour, &mut damage, &mut lent, &mut rebuild, &mut refused),
                    wm::bands::Step::Band(first, end) => {
                        let (top, bottom) = (y0 + first * cell.1, y0 + end * cell.1);
                        let hidden = shown_pointer.filter(|&(_, sy, size)| wm::bands::meets(top, bottom, sy, size.1));
                        if let Some((sx, sy, size)) = hidden { put_under(&screen, sx, sy, size, &under); }
                        let band = paint(&screen, &row_pixels, (x0, y0), cell, cols, &shown_background, (first * cols..end * cols).filter(|&i| shown_background[i] != 0), &backdrop, &mut damage, &mut reef_shown);
                        (cells_drawn.0, cells_drawn.1) = (cells_drawn.0 + band.0, cells_drawn.1 + band.1);
                        if let Some((sx, sy, size)) = hidden {
                            under = save_under(&screen, sx, sy, size);
                            draw_pointer(&screen, sx, sy, size, colour);
                            damage.add((sx, sy, size.0, size.1));
                        }
                    }
                });
                expanded = expanding.elapsed();
            }
            if !repainted { frame_began = None; }
        }
        // What the frame changed, shown on its screens; a desk refused for good gives way to wm's own screen.
        present(&mut lent, &mut damage, &mut rebuild, &mut refused);
        // A whole screen's new frame handed on to the compositor: its count of changes, in its header (window.wit 2.1).
        if let Some((id, changes)) = handed.take() {
            if let Some(live) = manager.lives.iter_mut().find(|l| l.id == id) { live.surface.hand_on(changes); live.handed = changes; }
        }
        spans.add(Phase::Expansion, expanded);
        spans.add(Phase::Composition, drawn.elapsed().saturating_sub(expanded));
        if let Some(line) = moves.line() { mind::println!("{line}"); }
        let after = mind::time::uptime_ms();
        let after_ns = mind::time::monotonic_ns();
        // The input's stages up to its pixels handed on; the minute's line (205-APP-0193).
        if events > 0 {
            // A move drawn at once was shown then; anything else with the frame (205-APP-0193).
            let (began, ended) = shown_at.unwrap_or((drawn.0, after_ns));
            latency.add(wm::latency::Pass { waiting, to_frame: began.saturating_sub(reading), frame: ended.saturating_sub(began), events, background: background_moved || stamps.background });
        }
        stamps.background = background_moved;
        if latency.due(after_ns) {
            if let Some(line) = latency.line(after_ns) { mind::println!("[WM] INPUT TO PRESENT: {}", line); }
            latency = wm::latency::Latency::new(after_ns);
        }
        if let Some(began) = frame_began {
            // The phases of the minute's frames beside their time (000-APP-0188). Every span starts at the first frame's
            // end: wm's start and its first frame are not frames' time.
            let first = !frame_times.logged;
            spans.frame(cells_drawn.0, cells_drawn.1);
            if frame_times.add(after - began, after, &backdrop, free) {
                if !first { if let Some(line) = spans.minute.line(after_ns) { mind::println!("[WM] BACKGROUND PHASES: {}", line); } }
                spans.minute = Phases::new(after_ns);
                if first { (spans.part, spans.all) = (spans.part.as_ref().map(|_| Phases::new(after_ns)), spans.all.as_ref().map(|_| Phases::new(after_ns))); }
            }
        }
        // The run's lines, and at its end its sum; then wm leaves as when detached (000-APP-0180). Each with its phases
        // (000-APP-0188).
        let part_phases = |spans: &mut Spans| if let Some(p) = spans.part.as_mut() {
            if let Some(line) = p.line(after_ns) { mind::println!("[WM] REEF PHASES: {}", line); }
            *p = Phases::new(after_ns);
        };
        if let (Some(t), Some(scene)) = (tally.as_mut(), backdrop.scene.as_ref()) {
            if let Some(line) = frame_began.and_then(|began| t.add(after - began, after, scene)) { mind::println!("{}", line); part_phases(&mut spans); }
            if t.done(after) {
                if let Some(line) = t.rest(after, scene) { mind::println!("{}", line); part_phases(&mut spans); }
                mind::println!("{}", t.summary(after, scene));
                if let Some(line) = spans.all.as_ref().and_then(|a| a.line(after_ns)) { mind::println!("[WM] REEF RUN PHASES: {}", line); }
                if let Some(line) = latency.line(after_ns) { mind::println!("[WM] INPUT TO PRESENT: {}", line); }
                if lent.as_ref().is_some_and(|l| l.taken) { let _ = mind::idl::wire::with_timeout(DESK_MS, || display::desk_gone(DISPLAY)); }
                let _ = api::detach(BROKER);
                mind::println!("[WM] DONE");
                return;
            }
        }
        // Until the pattern's next frame is due, 30 ms at most so that keys and the mouse are not kept waiting.
        // Input read between bands is not in the kernel's queue to end the sleep: none then (205-APP-0193).
        let wait = if !held.is_empty() { 0 } else if busy { 5 } else if !sleep.held() && backdrop.ticking() { next_pattern.saturating_sub(after).clamp(1, 30) } else { 30 };
        let waited = Elapsed::start();
        if wait > 0 { mind::time::sleep(wait); }
        let slept = waited.elapsed();
        spans.add(Phase::Waiting, slept);
        stamps.sleep(slept);
        // A wake that came late: the waiting stage leaves the sleep out (205-APP-0193).
        if wait > 0 { latency.slept(wait as u64 * 1_000_000, slept); }
        spans.asked(wait);
    }
}
