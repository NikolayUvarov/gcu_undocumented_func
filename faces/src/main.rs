#![no_std]
#![no_main]
// faces (205-APP-0195): one state, two faces. The owner holds a recorder-like state (recording or stopped, frames
// counted) and starts each face as a program of its own with a badged copy of its endpoint: the text face (mind::tui,
// its own screen or a text window) and the window face (a pixel window). Each asks for the state, shows it, and changes
// it on R; the other sees the change at its next look. The view comes from --view, else data/faces.conf, else text.
extern crate alloc;

mod state;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_GRANT, CAP_KIND_ENDPOINT, CAP_READ, CAP_WRITE, ERR_TIMEOUT, SLOT_INIT, SLOT_WINDOW};
use mind::idl::loader;
use mind::ipc::{self, Endpoint, Message};
use mind::time::uptime_ms;
use mind::tui::{Line, Rect, Style, Terminal};
use state::*;

// Console: the owner's lines go to the shell that started it. The window broker's client, when lent, goes on to the faces.
mind::request!(REQUEST_CONSOLE | REQUEST_WINDOW);

// Where a capability that comes with a message lands: no fixed slot of a program.
const RECEIVE: usize = 21;
// A face looks at the state this often (ms).
const LOOK_MS: u32 = 100;

mind::entry!(main);

fn main(info: &'static BootInfo) {
    mind::about!(USAGE);
    match role(mind::process::args_str()) {
        Ok(Role::Owner { view, seconds, auto }) => owner(view, seconds, auto),
        Ok(Role::Face { face: Face::Text, auto }) => text_face(info, auto),
        Ok(Role::Face { face: Face::Window, auto }) => window_face(info, auto),
        Err(error) => mind::println!("{}", error),
    }
}

// The view data/faces.conf names; None without the file. Any program reads the boot disk; none is needed to write.
fn setting() -> Result<Option<View>, String> {
    let file = match mind::fs::File::open(CONF) {
        Ok(file) => file,
        Err(mind::fs::Error::NotFound) => return Ok(None),
        Err(error) => return Err(format!("{}: {:?}", CONF, error)),
    };
    let mut bytes = alloc::vec![0u8; file.size().min(4096)];
    let got = file.read_at(0, &mut bytes).map_err(|error| format!("{}: {:?}", CONF, error))?;
    conf_view(core::str::from_utf8(&bytes[..got]).map_err(|_| format!("{}: not text", CONF))?)
}

// A face started through the loader: `faces --face …` with a copy of the owner's endpoint badged for it in SLOT_INIT,
// and the window broker's client when it shows itself in a window. Nothing else of the owner's.
fn start(endpoint: Endpoint, face: Face, auto: bool, window: bool) -> Result<u64, mind::Error> {
    let to = |error: loader::Error| mind::Error::Other(error as usize);
    let args = format!("--face {}{}", face.arg(), if auto { " --auto" } else { "" });
    let session = loader::begin(Endpoint::LOADER, "faces", &args)?.map_err(to)?;
    let copy = ipc::mint_badged(endpoint.0, CAP_WRITE | CAP_GRANT, face.badge());
    let lent = copy.and_then(|copy| { let lent = loader::grant(Endpoint::LOADER, session, SLOT_INIT as u8, copy); let _ = ipc::drop_cap(copy); lent?.map_err(to) });
    let lent = lent.and_then(|()| if window { loader::grant(Endpoint::LOADER, session, SLOT_WINDOW as u8, SLOT_WINDOW)?.map_err(to) } else { Ok(()) });
    // The loader spawns the face, so only it can watch it: its exit notice comes to the owner's endpoint (loader 1.11).
    let lent = lent.and_then(|()| {
        let notices = ipc::mint(endpoint.0, CAP_READ, 0, 0)?;
        let watched = loader::watch(Endpoint::LOADER, session, notices);
        let _ = ipc::drop_cap(notices);
        watched?.map_err(to)
    });
    if let Err(error) = lent { let _ = loader::abort(Endpoint::LOADER, session); return Err(error); }
    loader::commit(Endpoint::LOADER, session)?.map_err(to)
}

fn reply(state: State) { let words = state.words(); let _ = ipc::reply(&Message::new(words[0], words[1])); }

// The owner: the state, its faces, and its end.
fn owner(view: Option<View>, seconds: Option<u32>, auto: bool) {
    let setting = if view.is_some() { None } else { setting().unwrap_or_else(|error| { mind::println!("[FACES] {}; THE DEFAULT VIEW", error); None }) };
    let (view, from) = chosen(view, setting);
    mind::println!("[FACES] VIEW {} ({})", view.name(), from);
    let Ok(endpoint) = Endpoint::create() else { mind::println!("[FACES] NO ENDPOINT: ENDING"); return };
    let broker = mind::dev::cap_info(SLOT_WINDOW).0 == CAP_KIND_ENDPOINT;
    // Each face: which, its PID, and the revision it last said it shows.
    let mut faces: Vec<(Face, u64, Option<u32>)> = Vec::new();
    for face in [Face::Text, Face::Window] {
        if !(face == Face::Text && view.text() || face == Face::Window && view.window()) { continue; }
        if face == Face::Window && !broker {
            mind::println!("[FACES] NO WINDOW FACE: NO WINDOW BROKER'S CLIENT WAS LENT (START faces FROM THE SHELL'S WINDOW UNDER wm)");
            continue;
        }
        // The text face is a text window too when both are shown in windows; alone, it is on a screen of its own.
        let window = face == Face::Window || view == View::Both && broker;
        match start(endpoint, face, auto, window) {
            Ok(pid) => {
                mind::println!("[FACES] {} FACE STARTED, PID {}, {}", face.name(), pid, if window { "IN A WINDOW" } else { "ON ITS OWN SCREEN (fg PID SHOWS IT)" });
                faces.push((face, pid, None));
            }
            Err(error) => mind::println!("[FACES] THE {} FACE DID NOT START: {:?}", face.name(), error),
        }
    }
    if view != View::None && faces.is_empty() { mind::println!("[FACES] NO FACE STARTED: ENDING"); return; }
    let began = uptime_ms() as u64;
    // The frames counted before the recording last started, and when it started.
    let (mut state, mut before, mut since) = (State::default(), 0, None::<u64>);
    let mut said = began;
    loop {
        let now = uptime_ms() as u64;
        state.frames = frames(before, since.map(|at| now - at));
        if let Some(seconds) = seconds.filter(|&s| now - began >= s as u64 * 1000) {
            mind::println!("[FACES] ENDED AFTER {} S: {}", seconds, state.line());
            return;
        }
        if view == View::None && now - said >= 1000 { said = now; mind::println!("[FACES] {}", state.line()); }
        let request = match endpoint.recv_timeout(RECEIVE, LOOK_MS) {
            Ok(request) => request,
            Err(mind::Error::Other(ERR_TIMEOUT)) => continue,
            Err(error) => { mind::println!("[FACES] RECEIVE: {:?}; ENDING", error); return; }
        };
        if let Some(exit) = request.exit {
            if let Some(at) = faces.iter().position(|f| f.1 == exit.pid) {
                mind::println!("[FACES] THE {} FACE ENDED", faces.remove(at).0.name());
                if faces.is_empty() { mind::println!("[FACES] NO FACE LEFT, {}; ENDING (faces --help SAYS HOW TO START IT AGAIN)", state.line()); return; }
            }
            continue;
        }
        if request.cap_received { let _ = ipc::drop_cap(RECEIVE); }
        if !request.is_call { continue; }
        let Some(face) = Face::of_badge(request.badge) else { reply(State::default()); continue };
        match request.data[0] {
            GET => {
                // The revision the face says it shows, plus one (0: none yet).
                let shown = (request.data[1] as u32).checked_sub(1);
                if let Some(entry) = faces.iter_mut().find(|f| f.0 == face).filter(|f| shown.is_some() && f.2 != shown) {
                    entry.2 = shown;
                    mind::println!("[FACES] THE {} FACE SHOWS STATE {}", face.name(), shown.unwrap_or(0));
                }
                reply(state);
            }
            TOGGLE => {
                if state.recording { before = state.frames; since = None; } else { since = Some(now); }
                state = state.toggled();
                mind::println!("[FACES] {} BY THE {} FACE", state.line(), face.name());
                reply(state);
            }
            CLOSE => { mind::println!("[FACES] THE {} FACE CLOSES", face.name()); reply(state); }
            _ => reply(state),
        }
    }
}

// A face's loop: a key or --auto changes the state, a look every LOOK_MS fetches it, and `draw` shows it when it
// changed. The owner's end ends the face.
fn face_loop(face: Face, auto: bool, mut draw: impl FnMut(State)) {
    let owner = Endpoint(SLOT_INIT);
    if mind::dev::cap_info(SLOT_INIT).0 != CAP_KIND_ENDPOINT { mind::println!("[FACES] {} FACE: NO OWNER (faces STARTS ITS FACES ITSELF)", face.name()); return; }
    let began = uptime_ms() as u64;
    let (mut auto, mut last) = (auto, None::<State>);
    loop {
        let key = mind::input::read_key();
        let typed = key.and_then(|k| k.char()).map(|c| c.to_ascii_lowercase());
        let code = if key.is_some_and(mind::input::is_escape) || typed == Some('q') {
            CLOSE
        } else if typed == Some('r') {
            TOGGLE
        } else if auto && uptime_ms() as u64 - began >= face.auto_ms() {
            auto = false;
            mind::println!("[FACES] {} FACE: CHANGING THE STATE BY ITSELF (--auto)", face.name());
            TOGGLE
        } else {
            GET
        };
        let shown = last.map_or(0, |s| s.revision as usize + 1);
        match owner.call_timeout(&Message::new(code, shown), 0, 2000) {
            Ok(_) if code == CLOSE => { mind::println!("[FACES] {} FACE: CLOSED", face.name()); return; }
            Ok(answer) => {
                let state = State::from_words(answer.data);
                if last != Some(state) { draw(state); last = Some(state); }
            }
            Err(mind::Error::Other(ERR_TIMEOUT)) => {}
            Err(error) => { mind::println!("[FACES] {} FACE: THE OWNER ENDED ({:?}); ENDING", face.name(), error); return; }
        }
        // In a window the wait ends early on input and publishes what was drawn (mind::windowed::wait).
        mind::time::sleep(LOOK_MS as usize);
    }
}

// The text face: a text menu with mind::tui, on its own screen or in a text window.
fn text_face(info: &'static BootInfo, auto: bool) {
    let Some(mut term) = Terminal::open(info, "faces: text") else { mind::println!("[FACES] TEXT FACE: NO SCREEN AND NO WINDOW"); return };
    mind::println!("[FACES] TEXT FACE: {}", if mind::windowed::active() { "IN A TEXT WINDOW" } else { "ON ITS OWN SCREEN" });
    let (plain, title, on) = (Style::new(0xC0C0C0, 0x000000), Style::new(0xFFFFFF, 0x000000), Style::new(0xFFFFFF, 0xA02020));
    face_loop(Face::Text, auto, |state| {
        {
            let mut grid = term.grid();
            grid.clear(plain);
            let area = Rect::new(0, 0, grid.area().w.min(44), grid.area().h.min(8));
            grid.frame_titled(area, Line::Single, " faces: the text face ", plain, title);
            grid.text(2, 2, if state.recording { " RECORDING " } else { " STOPPED " }, if state.recording { on } else { title });
            grid.text(2, 3, &format!("FRAME {}", state.frames), plain);
            grid.text(2, 4, &format!("STATE {}", state.revision), plain);
            grid.text(2, 6, "R: START OR STOP   Q: CLOSE THIS FACE", plain);
        }
        term.present();
    });
}

// The window face: a pixel window, red while it records, with the state written in it and a bar of the frames.
fn window_face(info: &'static BootInfo, auto: bool) {
    let mut shown = *mind::windowed::pixels(info, 320, 96, "faces: window");
    let Some(_) = mind::gfx::Screen::new(&shown) else { mind::println!("[FACES] WINDOW FACE: NO WINDOW AND NO SCREEN"); return };
    mind::println!("[FACES] WINDOW FACE: {}", if mind::windowed::active() { "IN A PIXEL WINDOW" } else { "ON ITS OWN SCREEN" });
    face_loop(Face::Window, auto, |state| {
        if let Some(resized) = mind::windowed::pixels_resized() { shown = resized; }
        let Some(screen) = mind::gfx::Screen::new(&shown) else { return };
        let (width, height) = (shown.width, shown.height);
        screen.clear(if state.recording { 0xA02020 } else { 0x303038 });
        screen.text16(8, 8, if state.recording { "RECORDING" } else { "STOPPED" }, 0xFFFFFF, None);
        screen.text16(8, 28, &format!("FRAME {}  STATE {}", state.frames, state.revision), 0xE0E0E0, None);
        screen.text16(8, 48, "R: START OR STOP  Q: CLOSE", 0xA0A0A0, None);
        let bar = (state.frames % 100) as usize * width.saturating_sub(16) / 100;
        screen.fill(8, height.saturating_sub(12), bar, 6, 0xF0F0F0);
        mind::windowed::flush();
    });
}
