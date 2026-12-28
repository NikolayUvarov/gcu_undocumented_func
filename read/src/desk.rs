//! The place of the worker that reads (266-APP-0337, MC-11.11): it has the bytes of one text, a room for its screen's dots
//! and one for words, and a way to call the program, which has the files, the window, the keys and the log. Whatever a text
//! does to the one that reads it, no more than this is in its reach.
use crate::canvas::Frame;
use crate::wire::{unpacked, Call, End, Event, What};
use alloc::string::String;
use core::cell::RefCell;
use core::ops::{Deref, DerefMut};
use mind::apart::{given, given_room, BACK, INPUT};
use mind::input::{Input, KeyEvent, Pointer};
use mind::ipc::{self, Endpoint, Message, Received};
use mind::mem::Mapping;

/// The slots the rooms come in for the screen's dots and for words.
const DOTS: usize = 11;
pub const WORDS: usize = 12;
/// Nobody is asked for events again so soon after there were none: whoever draws looks for them all the time.
const AGAIN_NS: u64 = 3_000_000;

/// Whom a line in the log is from is said by the program.
macro_rules! say { ($($arg:tt)*) => { crate::desk::say(format_args!($($arg)*)) }; }

/// A room for the screen's dots, and its size.
type Room = (Mapping, usize, usize);

#[derive(Default)]
struct Desk { words: Option<&'static mut [u8]>, /** The screen has another size. */ room: Option<Room>, /** An event waited for and not taken yet. */ event: Option<Input>, /** There were none at that time. */ none: u64, keeps: bool }

// A worker is one thread.
struct Own(RefCell<Desk>);
unsafe impl Sync for Own {}
static DESK: Own = Own(RefCell::new(Desk { words: None, room: None, event: None, none: 0, keeps: false }));

/// What a worker is to do, with which bytes; what it is told with them, and how pages look.
pub struct Start { pub what: u64, pub bytes: &'static [u8], pub told: String, pub looks: String }

/// At the start of `main`: what this worker is to do; None in the program itself.
pub fn start() -> Option<Start> {
    let (_, what) = mind::process::worker()?;
    let begun = || {
        let bytes = given(INPUT)?;
        let words = given_room(WORDS)?;
        let [told, looks, keeps] = <[String; 3]>::try_from(unpacked(words, 3)).ok()?;
        let mut desk = DESK.0.borrow_mut();
        (desk.words, desk.keeps) = (Some(words), !keeps.is_empty());
        Some(Start { what, bytes, told, looks })
    };
    Some(begun().unwrap_or_else(|| mind::process::exit()))
}

// The program answers, or it is gone, and this worker with it.
fn call(call: Call, receive: usize) -> Received {
    let [a, b] = call.words();
    Endpoint(BACK).call(&Message::new(a, b), receive).unwrap_or_else(|_| mind::process::exit())
}

fn words(what: What, text: &str) -> bool { let length = put(text); call(Call::Words(what, length), 0).data[0] != 0 }
fn put(text: &str) -> usize {
    let mut desk = DESK.0.borrow_mut();
    let Some(room) = &mut desk.words else { return 0 };
    let length = text.floor_char_boundary(room.len());
    room[..length].copy_from_slice(&text.as_bytes()[..length]);
    length
}

/// A line in the program's log.
pub fn say(line: core::fmt::Arguments) { words(What::Say, &alloc::fmt::format(line)); }
/// The text's record is kept; `first`: it is the last one read.
pub fn keep(record: &str, first: bool) { if !words(if first { What::First } else { What::Record }, record) { say!("THE PLACE IS NOT KEPT"); } }
/// Whether there is a place where texts' records are kept.
pub fn keeps() -> bool { DESK.0.borrow().keeps }
/// How pages look is kept.
pub fn looks(text: &str) { if !words(What::Looks, text) { say!("HOW PAGES LOOK IS NOT KEPT"); } }
/// In a window: its manager may show an on-screen keyboard.
pub fn wants_text(on: bool) { call(Call::Types(on), 0); }
/// A text read before is forgotten; whether it is.
pub fn forget(row: usize) -> bool { call(Call::Forget(row), 0).data[0] != 0 }

/// The worker ends, for the reason `why` if the text is none.
pub fn end(how: End, why: &str) -> ! {
    call(Call::End(if let End::Refused(_) = how { End::Refused(put(why)) } else { how }), 0);
    mind::process::exit()
}

// Asks for what comes next, and waits for it so long; what came is held.
fn ask(ms: u32) {
    let received = call(Call::Event(ms), DOTS);
    let mut desk = DESK.0.borrow_mut();
    match Event::of(received.data) {
        Event::Key(word) => desk.event = Some(Input::Key(KeyEvent::from_word(word))),
        Event::Pointer(p) => desk.event = Some(Input::Pointer(p)),
        Event::Sized(width, height) => desk.room = room(&received, width, height),
        Event::Nothing => desk.none = mind::time::monotonic_ns(),
    }
}
fn room(received: &Received, width: usize, height: usize) -> Option<Room> {
    if !received.cap_received { return None; }
    let room = Mapping::new(DOTS).ok();
    let _ = ipc::drop_cap(DOTS);
    room.filter(|room| room.len() / 4 >= width * height).map(|room| (room, width, height))
}

/// The next event, if there is one.
pub fn read_input() -> Option<Input> {
    if let Some(event) = DESK.0.borrow_mut().event.take() { return Some(event); }
    if mind::time::monotonic_ns() < DESK.0.borrow().none + AGAIN_NS { return None; }
    ask(0);
    DESK.0.borrow_mut().event.take()
}
/// Waits so many milliseconds for an event or another size of the screen.
pub fn wait(ms: usize) { if DESK.0.borrow().event.is_none() && !resize_pending() { ask(ms.min(u32::MAX as usize) as u32); } }
/// The screen has another size, which was not taken yet.
pub fn resize_pending() -> bool { DESK.0.borrow().room.is_some() }

/// The program's screen or window, as its worker has it.
pub struct Canvas { frame: Frame, _room: Mapping }

impl Canvas {
    /// The program ends if it has no screen.
    pub fn open() -> Self {
        let received = call(Call::Screen, DOTS);
        let Event::Sized(width, height) = Event::of(received.data) else { mind::process::exit() };
        room(&received, width, height).map_or_else(|| mind::process::exit(), Self::on)
    }
    fn on((room, width, height): Room) -> Self { Self { frame: unsafe { Frame::at(room.as_ptr(), width, height) }, _room: room } }

    /// Takes another size of the screen; whether everything is to be drawn again.
    pub fn resized(&mut self) -> bool {
        let Some(room) = DESK.0.borrow_mut().room.take() else { return false };
        *self = Self::on(room);
        true
    }
    pub fn title(&self, title: &str) { words(What::Title, title); }
    pub fn show_all(&mut self) {
        // What is drawn for the size before is not shown.
        if resize_pending() { return; }
        call(Call::Show([0, 0, self.width.min(0xFFFF) as u16, self.height.min(0xFFFF) as u16]), 0);
    }
    /// The dot a pointer's event is at.
    pub fn at(&self, pointer: &Pointer) -> (usize, usize) { (pointer.x, pointer.y) }
}
impl Deref for Canvas { type Target = Frame; fn deref(&self) -> &Frame { &self.frame } }
impl DerefMut for Canvas { fn deref_mut(&mut self) -> &mut Frame { &mut self.frame } }
