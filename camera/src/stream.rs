//! A camera's stream through the video gateway (`video.wit`): its cameras and their modes, the one in use, and the
//! buffer its frames come into.
use crate::{modes, pick};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{CAP_GRANT, CAP_READ, CAP_WRITE, SLOT_CAMERA};
use mind::idl::video as idl;
use mind::ipc::Endpoint;
use mind::mem::Pages;

const CAMERA: Endpoint = Endpoint(SLOT_CAMERA);

/// The stream's size and rate: as asked, or a mode's own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shape { pub width: usize, pub height: usize, pub rate: u8 }

impl Shape {
    pub fn bytes(&self) -> usize { self.width * self.height * 4 }
    pub fn of(mode: &idl::Mode) -> Self { Self { width: mode.width as usize, height: mode.height as usize, rate: mode.rate.max(1) } }
}

/// The frame buffer the gateway writes into: shared once, lent writable for each read and revoked after it.
pub struct Buffer { pages: Pages, cap: usize }

// A buffer given up for another mode's takes its shared capability with it; the pages go after.
impl Drop for Buffer { fn drop(&mut self) { let _ = mind::ipc::drop_cap(self.cap); } }

impl Buffer {
    /// A buffer for frames of `bytes`; None without the memory or the share.
    pub fn new(bytes: usize) -> Option<Buffer> { let pages = Pages::new(bytes)?; let cap = pages.share().ok()?; Some(Buffer { pages, cap }) }

    /// The stream's next frame, waited for.
    pub fn read(&mut self, bytes: usize) -> Result<(idl::Frame, &[u32]), String> {
        let lent = mind::ipc::mint(self.cap, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0).map_err(|e| format!("cannot lend the buffer: {:?}", e))?;
        let read = idl::read(CAMERA, bytes as u32, lent);
        let _ = mind::ipc::revoke(self.cap);
        read.map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("read: {:?}", e))?;
        let frame = idl::frame(CAMERA).map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("frame: {:?}", e))?;
        let pixels = unsafe { core::slice::from_raw_parts(self.pages.as_slice().as_ptr() as *const u32, bytes / 4) };
        Ok((frame, pixels))
    }
}

fn open(camera: usize, shape: Shape) -> Result<(), String> {
    match idl::open(CAMERA, camera as u8, shape.width as u16, shape.height as u16, shape.rate) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(format!("{:?}", error)),
        Err(error) => Err(format!("the gateway does not answer: {:?}", error)),
    }
}

/// Gives the camera back.
pub fn close() { let _ = idl::close(CAMERA); }

fn modes_of(camera: usize) -> Vec<idl::Mode> {
    let why = match idl::modes(CAMERA, camera as u8) { Ok(Ok(list)) => return list.as_slice().to_vec(), Ok(Err(error)) => format!("{:?}", error), Err(error) => format!("{:?}", error) };
    mind::println!("[CAMERA] THE GATEWAY LISTS NO MODES FOR CAMERA {}: {}", camera, why);
    Vec::new()
}

/// The cameras the gateway lists, the one shown, its modes and the one in use.
pub struct Cameras { list: mind::idl::codec::List<idl::Camera, 4>, pub current: usize, pub modes: Vec<idl::Mode>, mode: Option<usize>, /** The mode in use, in words. */ pub mode_text: String }

impl Cameras {
    /// The gateway's cameras, number `camera` chosen; nothing is opened yet.
    pub fn new(camera: u8) -> Result<Self, String> {
        let list = idl::cameras(CAMERA).unwrap_or_default();
        let current = pick::chosen(camera, list.len())?;
        Ok(Self { list, current, modes: modes_of(current), mode: None, mode_text: String::new() })
    }
    pub fn count(&self) -> usize { self.list.len() }
    pub fn name(&self) -> &str { self.list.as_slice()[self.current].name.as_str() }
    pub fn title(&self) -> String {
        let title = pick::title(self.current, self.list.len(), self.name());
        if self.mode_text.is_empty() { title } else { format!("{title}, {}", self.mode_text) }
    }
    pub fn offered(&self) -> Vec<bool> { self.modes.iter().map(|m| m.offered).collect() }

    /// The largest picture and the highest rate the camera gives, by its own word.
    pub fn most(&self) -> Shape { let c = &self.list.as_slice()[self.current]; Shape { width: c.width as usize, height: c.height as usize, rate: c.rate.max(1) } }

    /// Opens the camera chosen at `shape`, with a buffer for its frames.
    pub fn open(&mut self, shape: Shape) -> Result<Buffer, String> {
        open(self.current, shape).map_err(|e| format!("cannot open {} at {}x{} {}/s: {}", self.name(), shape.width, shape.height, shape.rate, e))?;
        let Some(buffer) = Buffer::new(shape.bytes()) else { close(); return Err(String::from("no memory for a frame")) };
        Ok(buffer)
    }

    /// After an open: what the gateway opened (video.wit 1.1's `opened`), in the log and the title.
    pub fn opened(&mut self, shape: Shape) {
        let mut line = format!("[CAMERA] OPENED {} {}X{} AT {}/S", self.name(), shape.width, shape.height, shape.rate);
        (self.mode, self.mode_text) = (None, String::new());
        if let Ok(Ok(o)) = idl::opened(CAMERA) {
            let count = self.modes.len();
            let what = modes::describe(o.mode.encoding as usize, o.mode.width, o.mode.height, o.mode.rate);
            if (o.index as usize) < count {
                self.mode = Some(o.index as usize);
                line += &format!(": MODE {} (OF 0 TO {}), {}", o.index, count - 1, what);
            } else {
                line += &format!(": NONE OF ITS {} MODES, {}", count, what);
            }
            if o.scaled { line += ", SCALED BY THE GATEWAY"; }
            self.mode_text = what;
        }
        mind::println!("{}", line);
        if let Some(surface) = mind::windowed::surface() { surface.set_title(&self.title()); }
    }

    /// The next mode the gateway offers of this camera, or the one before; None when there is no other.
    pub fn step(&self, forward: bool) -> Option<Shape> { modes::step(&self.offered(), self.mode, forward).map(|index| Shape::of(&self.modes[index])) }

    /// The stream at another size and rate, with a buffer of that size, or why not: then it is as it was.
    pub fn reshape(&mut self, before: Shape, shape: Shape) -> Result<Buffer, String> {
        let buffer = Buffer::new(shape.bytes()).ok_or_else(|| format!("no memory for a frame of {}x{}", shape.width, shape.height))?;
        close();
        let opened = open(self.current, shape);
        if let Err(why) = &opened { self.back(shape, before, why); }
        self.opened(if opened.is_ok() { shape } else { before });
        opened.map(|()| buffer)
    }

    /// The stream of the next camera, at the size and rate `shape` finds for it, or why not: then it is as it was.
    pub fn next(&mut self, before: Shape, shape: impl Fn(&Self) -> Shape) -> Result<(Shape, Buffer), String> {
        if self.count() < 2 { mind::println!("[CAMERA] ONE CAMERA ONLY: {}", self.name()); return Err(String::from("there is one camera only")); }
        let from = self.current;
        self.current = pick::next(from, self.count());
        let modes = core::mem::replace(&mut self.modes, modes_of(self.current));
        let shape = shape(self);
        let opened = match Buffer::new(shape.bytes()) {
            Some(buffer) => { close(); open(self.current, shape).map(|()| buffer) }
            None => Err(format!("no memory for a frame of {}x{}", shape.width, shape.height)),
        };
        match opened {
            Ok(buffer) => {
                mind::println!("[CAMERA] SWITCHED TO {} ({}/{})", self.name(), self.current + 1, self.count());
                self.opened(shape);
                Ok((shape, buffer))
            }
            Err(why) => {
                let why = format!("{} did not open: {}", self.name(), why);
                (self.current, self.modes) = (from, modes);
                self.back(shape, before, &why);
                self.opened(before);
                Err(why)
            }
        }
    }

    // What did not open is told, and the stream before it opened again.
    fn back(&self, shape: Shape, before: Shape, why: &str) {
        mind::println!("[CAMERA] {}X{} AT {}/S DID NOT OPEN ({}); BACK TO {} AT {}X{} {}/S", shape.width, shape.height, shape.rate, why, self.name(), before.width, before.height, before.rate);
        close();
        let _ = open(self.current, before);
    }
}
