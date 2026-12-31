#![no_std]
#![no_main]
// pixwin: a pixel window as a port starts one (205-APP-0194), commented for the porter. Three parts, kept apart:
// - the source: frames at its own rate, from a camera through the video gateway (video.wit, the client wm lends for
//   REQUEST_CAMERA) or from the synthetic source when there is none; it runs whether or not anyone looks;
// - the view: a pixel window through the window broker (window.wit, `mind::windowed::Window`), resized by the window
//   manager, with its keys and pointer; the window manager may close it, and the view's surface goes back then;
// - the pace: the view is drawn only after something changed, and at most `-r` times a second.
// With -o a closed view opens again after that many seconds, the source still running, as a recorder's preview would
// when its control asks for it; without, closing the view ends the program. See docs/api/pixel-window.md.
extern crate alloc;
mod view;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use mind::abi::{event_key, pointer_absolute_fields, BootInfo, CAP_GRANT, CAP_KIND_ENDPOINT, CAP_READ, CAP_WRITE, ERR_TIMEOUT, KEY_POINTER, POINTER_LEFT, SLOT_CAMERA, SLOT_WINDOW};
use mind::idl::video;
use mind::idl::window as api;
use mind::ipc::Endpoint;
use mind::keys::{Code, Key};
use mind::mem::Pages;
use mind::window::{Kind, STATE_HIDDEN};
use mind::windowed::Window;
use view::{Fit, Marker, Options, Pace, Ticks};

mind::request!(REQUEST_CAMERA);

const BROKER: Endpoint = Endpoint(SLOT_WINDOW);
const CAMERA: Endpoint = Endpoint(SLOT_CAMERA);
// A window's surface arrives in this free slot (as `mind::windowed`'s does), and is free again once mapped.
const RECEIVE: usize = 21;
// A wait is cut into slices: a wake the manager sent while the program was busy is late by at most this.
const SLICE_MS: u64 = 50;

fn now() -> u64 { mind::time::monotonic_ns() }

fn fail(message: &str) -> ! { mind::println!("pixwin: {}", message); mind::process::exit_with(1) }

// A camera's frame buffer: shared once, lent writable to the gateway for each read and taken back after it.
struct Buffer { pages: Pages, cap: usize }

impl Drop for Buffer { fn drop(&mut self) { let _ = mind::ipc::drop_cap(self.cap); } }

impl Buffer {
    fn new(bytes: usize) -> Option<Buffer> { let pages = Pages::new(bytes)?; let cap = pages.share().ok()?; Some(Buffer { pages, cap }) }

    // The next frame: the gateway answers when it has one newer than the last it gave, so this paces the loop.
    fn read(&mut self, bytes: usize) -> Result<(video::Frame, &[u32]), String> {
        let lent = mind::ipc::mint(self.cap, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0).map_err(|e| format!("cannot lend the buffer: {:?}", e))?;
        let read = video::read(CAMERA, bytes as u32, lent);
        let _ = mind::ipc::revoke(self.cap);
        read.map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("read: {:?}", e))?;
        let frame = video::frame(CAMERA).map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("frame: {:?}", e))?;
        Ok((frame, unsafe { core::slice::from_raw_parts(self.pages.as_slice().as_ptr() as *const u32, bytes / 4) }))
    }
}

// The source: the synthetic one renders frame n when it is due; a camera's next read waits for its next frame.
enum Source {
    Synthetic { ticks: Ticks, pixels: Vec<u32>, number: Option<u64> },
    Camera { buffer: Buffer, latest: Vec<u32>, number: u64 },
}

struct Feed { source: Source, size: (usize, usize), rate: u32, name: String, frames: u64 }

impl Feed {
    fn open(options: &Options) -> Result<Feed, String> {
        let (w, h) = options.size;
        let camera = match options.source {
            view::Source::Synthetic => None,
            view::Source::Camera(n) => Some(n),
            // A camera when the launcher lent one and the gateway lists one.
            view::Source::Auto => (mind::dev::cap_info(SLOT_CAMERA).0 == CAP_KIND_ENDPOINT && video::cameras(CAMERA).is_ok_and(|l| l.len() > 0)).then_some(0),
        };
        let Some(index) = camera else {
            let rate = options.frames.unwrap_or(25);
            let source = Source::Synthetic { ticks: Ticks::new(now(), rate), pixels: vec![0; w * h], number: None };
            return Ok(Feed { source, size: (w, h), rate, name: String::from("synthetic"), frames: 0 });
        };
        if mind::dev::cap_info(SLOT_CAMERA).0 != CAP_KIND_ENDPOINT { return Err(String::from("-c: no camera was lent (start pixwin from wm, or allow the camera)")); }
        let list = video::cameras(CAMERA).map_err(|e| format!("the gateway does not answer: {:?}", e))?;
        let name = list.as_slice().get(index as usize).map(|c| String::from(c.name.as_str())).ok_or_else(|| format!("-c {}: the gateway lists {} cameras", index, list.len()))?;
        let rate = options.frames.unwrap_or(10);
        let (mut w, mut h, mut rate) = (w, h, rate);
        match video::open(CAMERA, index, w as u16, h as u16, rate as u8) {
            Ok(Ok(())) => {}
            // Another program holds the camera, a recorder for one: its stream is read beside it (video.wit 1.3), at the
            // size and rate that program chose, and ends with it.
            Ok(Err(video::Error::Busy)) => match video::follow(CAMERA, index) {
                Ok(Ok(f)) => {
                    (w, h, rate) = (f.width as usize, f.height as usize, f.rate.max(1) as u32);
                    mind::println!("[PIXWIN] FOLLOWS {} OF ANOTHER PROGRAM: {}X{} AT {}/S", name, w, h, rate);
                }
                other => return Err(format!("cannot follow {}, which another program holds: {:?}", name, other)),
            },
            other => return Err(format!("cannot open {} at {}x{} {}/s: {:?}", name, w, h, rate, other)),
        }
        let Some(buffer) = Buffer::new(w * h * 4) else { let _ = video::close(CAMERA); return Err(String::from("no memory for a frame")) };
        Ok(Feed { source: Source::Camera { buffer, latest: vec![0; w * h], number: 0 }, size: (w, h), rate, name, frames: 0 })
    }

    // A new frame since the last call: Some(its number). A camera waits here for it.
    fn poll(&mut self) -> Result<Option<u64>, String> {
        let (w, h) = self.size;
        let fresh = match &mut self.source {
            Source::Synthetic { ticks, pixels, number } => {
                let due = ticks.number(now());
                if *number == Some(due) { return Ok(None); }
                view::synthetic(due, w, h, pixels);
                *number = Some(due);
                due
            }
            Source::Camera { buffer, latest, number } => {
                let (frame, pixels) = buffer.read(w * h * 4)?;
                latest.copy_from_slice(pixels);
                *number = frame.sequence as u64;
                *number
            }
        };
        self.frames += 1;
        Ok(Some(fresh))
    }

    fn pixels(&self) -> &[u32] { match &self.source { Source::Synthetic { pixels, .. } => pixels, Source::Camera { latest, .. } => latest } }

    // The source's frame number now.
    fn number(&self) -> u64 { match &self.source { Source::Synthetic { number, .. } => number.unwrap_or(0), Source::Camera { number, .. } => *number } }

    // When the synthetic source's next frame is due (None for a camera: its read waits).
    fn next_at(&self) -> Option<u64> { match &self.source { Source::Synthetic { ticks, .. } => Some(ticks.next_at(now())), Source::Camera { .. } => None } }

    fn close(&mut self) { if matches!(self.source, Source::Camera { .. }) { let _ = video::close(CAMERA); } }
}

// A view: the window, its size and room, where the frame goes in it, and what it was asked for and not done yet.
struct View { number: u32, window: Window, size: (usize, usize), room: (usize, usize), fit: Fit, opened: u64, refreshes: u64, asked: Option<(usize, usize)>, buttons: u8 }

impl View {
    // A pixel window with room for the screen, so the manager can give it any size up to it; one of the source's size
    // alone when the broker has no memory for that. The waker lets the manager end the program's waits.
    fn open(number: u32, screen: (usize, usize), feed: &Feed, waker: Option<Endpoint>, refreshes: u64) -> Option<View> {
        let size = feed.size;
        let room = (screen.0.clamp(size.0, view::MAX_SIZE.0), screen.1.clamp(size.1, view::MAX_SIZE.1));
        let title = format!("pixwin: {} {}x{} at {}/s", feed.name, size.0, size.1, feed.rate);
        let (window, room) = match Window::open(BROKER, RECEIVE, Kind::Pixels, room, size, &title) {
            Some(window) => (window, room),
            None => (Window::open(BROKER, RECEIVE, Kind::Pixels, size, size, &title)?, size),
        };
        if let Some(waker) = waker { let _ = api::wake(BROKER, window.id(), waker.0); }
        mind::println!("[PIXWIN] VIEW {} OPENED: WINDOW {}, {}X{} WITH ROOM FOR {}X{}; THE SOURCE AT FRAME {}", number, window.id(), size.0, size.1, room.0, room.1, feed.number());
        Some(View { number, window, size, room, fit: view::fit(size, feed.size), opened: now(), refreshes, asked: None, buttons: 0 })
    }

    // Whether the manager closed the window, asked for a size or queued input; a size is kept until it is taken.
    fn look(&mut self) -> bool {
        let surface = self.window.surface();
        if let Some(size) = surface.wanted() { self.asked = Some(size); }
        self.window.closed() || self.asked.is_some() || surface.queued() > 0
    }

    // The size the manager asked for, as much of it as the room holds: the picture is fitted to it again.
    fn resize(&mut self, source: (usize, usize), marker: &mut Marker) -> bool {
        let Some((w, h)) = self.asked.take() else { return false };
        let size = (w.clamp(1, self.room.0), h.clamp(1, self.room.1));
        if size == self.size || !self.window.surface().set_size(size.0, size.1) { return false; }
        marker.resized(self.size, size);
        (self.size, self.fit) = (size, view::fit(size, source));
        mind::println!("[PIXWIN] VIEW {} SIZE {}X{}", self.number, size.0, size.1);
        true
    }

    fn draw(&self, frame: &[u32], source_width: usize, marker: Marker) {
        let surface = self.window.surface();
        let pixels = unsafe { core::slice::from_raw_parts_mut(surface.content() as *mut u32, self.size.0 * self.size.1) };
        view::draw(pixels, self.size, &self.fit, frame, source_width, (marker.x, marker.y));
        surface.changed(None);
    }
}

#[derive(PartialEq, Eq)]
enum Asked { Nothing, Changed, Quit }

// The view's keys and pointer: arrows move the marker, a press of the left button puts it under the pointer, Enter
// pauses and resumes the picture, Esc or q ends the program.
fn input(view: &mut View, marker: &mut Marker, paused: &mut bool) -> Asked {
    let mut asked = Asked::Nothing;
    while let Some(word) = view.window.event() {
        if event_key(word) == KEY_POINTER {
            let Some((buttons, x, y, _)) = pointer_absolute_fields(word) else { continue };
            let pressed = buttons & POINTER_LEFT != 0 && view.buttons & POINTER_LEFT == 0;
            view.buttons = buttons;
            if pressed && marker.at_pixel((x, y), view.size) { mind::println!("[PIXWIN] CLICK AT PIXEL {},{}: MARKER {},{}", x, y, marker.x, marker.y); asked = Asked::Changed; }
            continue;
        }
        let Some(key) = Key::from_event(word) else { continue };
        let (dx, dy, name) = match key.code() {
            Code::Left => (-1, 0, "LEFT"), Code::Right => (1, 0, "RIGHT"), Code::Up => (0, -1, "UP"), Code::Down => (0, 1, "DOWN"),
            // Pausing keeps what is on view; resuming shows the source as it is now.
            Code::Enter => { *paused = !*paused; if !*paused { asked = Asked::Changed; } continue; }
            Code::Esc => return Asked::Quit,
            _ if matches!(key.latin(), Some('q' | 'Q')) => return Asked::Quit,
            _ => continue,
        };
        if marker.step(dx, dy, view.size) { mind::println!("[PIXWIN] KEY {}: MARKER {},{}", name, marker.x, marker.y); asked = Asked::Changed; }
    }
    asked
}

// Sleeps up to `ms`, ending early when the view has something to do (the manager wakes it through `waker`).
fn wait(view: Option<&mut View>, waker: Option<Endpoint>, ms: u64) {
    let start = now();
    let mut view = view;
    loop {
        if view.as_deref_mut().is_some_and(View::look) { return; }
        let elapsed = (now() - start) / 1_000_000;
        if elapsed >= ms { return; }
        let slice = (ms - elapsed).min(SLICE_MS).max(1);
        match (view.is_some(), waker) {
            (true, Some(waker)) => match waker.recv_timeout(RECEIVE, slice as u32) {
                Ok(received) => { if received.cap_received { let _ = mind::ipc::drop_cap(RECEIVE); } }
                Err(mind::Error::Other(ERR_TIMEOUT)) => {}
                Err(_) => { mind::time::sleep(slice as usize); }
            },
            _ => { mind::time::sleep(slice as usize); }
        }
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("pixwin — a pixel window as a port starts one: a picture from a camera (or a synthetic one), resized with its window,\nwith keys, the mouse and a bounded refresh (205-APP-0194; docs/api/pixel-window.md). Start it from wm.\nUsage: pixwin [-r refreshes/s] [-z WxH] [-f frames/s] [-s | -c n] [-o seconds]   (default: at most 10 refreshes a second, 320x240)\n-s: the synthetic source even with a camera. -c n: camera n. -f: the source's frames a second (25 synthetic, 10 a camera).\n-o: a closed window opens again after that many seconds, the source still running (default: closing it ends pixwin).\nArrows move the marker, a click puts it there, Enter pauses and resumes the picture, Esc or q ends.");
    let options = match view::options(mind::process::args_str()) { Ok(o) => o, Err(e) => fail(&e) };
    if mind::dev::cap_info(SLOT_WINDOW).0 != CAP_KIND_ENDPOINT { fail("pixwin shows itself in a window: start it from wm (Alt+R) or from the shell's window there") }
    let mut feed = match Feed::open(&options) { Ok(feed) => feed, Err(e) => fail(&e) };
    mind::println!("[PIXWIN] SOURCE {} {}X{} AT {}/S; AT MOST {} REFRESHES A SECOND{}", feed.name, feed.size.0, feed.size.1, feed.rate, options.rate,
                   options.reopen.map_or(String::new(), |s| format!("; A CLOSED VIEW OPENS AGAIN AFTER {} S", s)));
    let screen = (info.width, info.height);
    let waker = Endpoint::create().ok();
    let ended = run(&options, &mut feed, screen, waker);
    feed.close();
    match ended { Ok(line) => mind::println!("[PIXWIN] {}", line), Err(e) => fail(&e) }
}

// The loop: the source, the view's input and size, a draw when one is due, and a wait for the next of these.
fn run(options: &Options, feed: &mut Feed, screen: (usize, usize), waker: Option<Endpoint>) -> Result<String, String> {
    let (started, mut views, mut pace) = (now(), 1u32, Pace::new(options.rate));
    let mut view = Some(View::open(1, screen, feed, waker, 0).ok_or("the window broker gave no window")?);
    let mut marker = Marker::centre(feed.size);
    // The frame the view shows: taken from the source at each refresh while the picture is not paused.
    let mut shown = vec![0u32; feed.size.0 * feed.size.1];
    let (mut paused, mut paused_at, mut reopen_at) = (false, (0u64, 0u64, 0u64), None::<u64>);
    pace.change();
    loop {
        let was_paused = paused;
        if feed.poll()?.is_some() && !paused && view.is_some() { pace.fresh(); }
        if let Some(v) = view.as_mut() {
            v.look();
            if v.window.closed() {
                let (ms, refreshes) = ((now() - v.opened) / 1_000_000, pace.refreshes - v.refreshes);
                let line = format!("VIEW {} CLOSED AFTER {} MS: {} REFRESHES, ITS SURFACE GIVEN BACK; THE SOURCE AT FRAME {}", v.number, ms, refreshes, feed.number());
                view = None; // the window is removed and its memory unmapped (Window's drop)
                let Some(seconds) = options.reopen else { return Ok(format!("{line}, STOPPED: {} FRAMES IN {} MS", feed.frames, (now() - started) / 1_000_000)) };
                mind::println!("[PIXWIN] {line}, GOING ON");
                reopen_at = Some(now() + seconds as u64 * 1_000_000_000);
            } else {
                if v.resize(feed.size, &mut marker) { pace.change(); }
                match input(v, &mut marker, &mut paused) { Asked::Quit => break, Asked::Changed => pace.change(), Asked::Nothing => {} }
                if was_paused && !paused {
                    mind::println!("[PIXWIN] RESUMED AFTER {} MS: {} REFRESHES WHILE PAUSED, THE SOURCE FROM FRAME {} TO {}", (now() - paused_at.0) / 1_000_000,
                                   pace.refreshes - paused_at.1, paused_at.2, feed.number());
                }
            }
        } else if reopen_at.is_some_and(|at| now() >= at) {
            views += 1;
            let Some(v) = View::open(views, screen, feed, waker, pace.refreshes) else { return Err(String::from("the window broker gave no window again")) };
            // No manager shows it (wm ended and closed every window): the program ends rather than run unseen.
            if v.window.surface().state() == STATE_HIDDEN { return Ok(format!("NO WINDOW MANAGER SHOWS VIEW {}: ENDED AT SOURCE FRAME {}", views, feed.number())); }
            marker = Marker::centre(v.size);
            (view, reopen_at, paused) = (Some(v), None, false); // a new view shows the source as it is now
            pace.change();
        }
        // A draw when one is due and a manager shows the window (a hidden one waits for it to be shown).
        let shown_now = view.as_ref().is_some_and(|v| v.window.surface().state() != STATE_HIDDEN);
        if let (Some(v), true) = (view.as_ref(), shown_now) {
            if pace.due_in(now()) == Some(0) {
                if !paused { shown.copy_from_slice(feed.pixels()); }
                v.draw(&shown, feed.size.0, marker);
                pace.drawn(now());
            }
        }
        // Counted from after this pass's draw; a frame that came before Enter and waits for its turn is not drawn.
        if paused && !was_paused {
            pace.pause();
            paused_at = (now(), pace.refreshes, feed.number());
            mind::println!("[PIXWIN] PAUSED AT SOURCE FRAME {}", feed.number());
        }
        // A camera's next read waits for its frame; else the loop sleeps until the next frame, draw or reopening.
        if let Some(next) = feed.next_at() {
            let mut until = next;
            if let (Some(due), true) = (pace.due_in(now()), shown_now) { until = until.min(now() + due); }
            if let Some(at) = reopen_at { until = until.min(at); }
            wait(view.as_mut(), waker, until.saturating_sub(now()).div_ceil(1_000_000));
        }
    }
    let views_shown = view.as_ref().map_or(0, |v| pace.refreshes - v.refreshes);
    drop(view);
    Ok(format!("ENDED AFTER {} MS: THE SOURCE {} FRAMES, {} VIEWS, {} REFRESHES ({} IN THE LAST VIEW)", (now() - started) / 1_000_000, feed.frames, views, pace.refreshes, views_shown))
}
