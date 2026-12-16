#![no_std]
#![no_main]
// camera: what a camera sees (issue 158), through the video gateway's client the shell lends in SLOT_CAMERA once the
// user agreed (REQUEST_CAMERA). It shows the stream on its screen (a window in wm), takes a still as a BMP, or records
// an AVI of Motion JPEG frames (as `record`, issue 093). While the stream is open the compositor shows the camera mark.
// The camera's modes (video.wit 1.1, 158-APP-0152): -m picks one, m and Shift+m step through those offered, each opened
// at its own size and rate; the mode in use is in the log and the title. A recording with -a has the microphone's sound
// beside the frames, Esc ends it early with its index, and -f repairs a file cut before its end (205-APP-0196).
extern crate alloc;
#[path = "../../shell/src/bmp.rs"]
mod bmp;
mod modes;
mod pick;
mod sound;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_GRANT, CAP_KIND_ENDPOINT, CAP_READ, CAP_WRITE, SLOT_CAMERA, SLOT_FILE};
use mind::avi::{self, Index};
use mind::fs::{File, MODE_WRITE};
use mind::gfx::Screen;
use mind::idl::video as idl;
use mind::ipc::Endpoint;
use mind::jpeg::{Encoder, Rows};
use mind::mem::Pages;

mind::request!(REQUEST_CAMERA | REQUEST_FILES);

const CAMERA: Endpoint = Endpoint(SLOT_CAMERA);
const QUALITY: u8 = 75;

struct Options { width: usize, height: usize, rate: u8, camera: u8, mode: Option<u16>, still: Option<String>, video: Option<(u32, String)>, sound: bool, fix: Option<String> }

// The stream's size and rate: as asked, or a mode's own.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape { width: usize, height: usize, rate: u8 }

impl Shape { fn bytes(&self) -> usize { self.width * self.height * 4 } }

fn options(args: &str) -> Result<Options, String> {
    let mut options = Options { width: 320, height: 240, rate: 10, camera: 0, mode: None, still: None, video: None, sound: false, fix: None };
    let mut words = args.split_whitespace();
    let usage = || String::from("usage: camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-t seconds [-a] video.avi] | camera -f video.avi");
    while let Some(word) = words.next() {
        match word {
            "-z" => {
                let (w, h) = words.next().and_then(|s| s.split_once(['x', 'X'])).ok_or_else(usage)?;
                (options.width, options.height) = (w.parse().map_err(|_| usage())?, h.parse().map_err(|_| usage())?);
            }
            "-r" => options.rate = words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?,
            "-c" => options.camera = words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?,
            "-m" => options.mode = Some(words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?),
            "-s" => options.still = Some(String::from(words.next().ok_or_else(usage)?)),
            "-t" => {
                let seconds = words.next().and_then(|s| s.parse().ok()).filter(|&s| s > 0).ok_or_else(usage)?;
                let mut path = words.next().ok_or_else(usage)?;
                if path == "-a" { options.sound = true; path = words.next().ok_or_else(usage)?; }
                options.video = Some((seconds, String::from(path)));
            }
            "-a" => options.sound = true,
            "-f" => options.fix = Some(String::from(words.next().ok_or_else(usage)?)),
            _ => return Err(usage()),
        }
    }
    if options.sound && options.video.is_none() { return Err(String::from("-a: sound only beside a recording (-t seconds video.avi)")); }
    if options.fix.is_some() && (options.video.is_some() || options.still.is_some()) { return Err(usage()); }
    Ok(options)
}

// The frame buffer the gateway writes into: shared once, lent writable for each read and revoked after it.
struct Buffer { pages: Pages, cap: usize }

// A buffer given up for another mode's takes its shared capability with it; the pages go after.
impl Drop for Buffer { fn drop(&mut self) { let _ = mind::ipc::drop_cap(self.cap); } }

impl Buffer {
    // A buffer for frames of `bytes`; None without the memory or the share.
    fn new(bytes: usize) -> Option<Buffer> { let pages = Pages::new(bytes)?; let cap = pages.share().ok()?; Some(Buffer { pages, cap }) }

    fn read(&mut self, bytes: usize) -> Result<(idl::Frame, &[u32]), String> {
        let lent = mind::ipc::mint(self.cap, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0).map_err(|e| format!("cannot lend the buffer: {:?}", e))?;
        let read = idl::read(CAMERA, bytes as u32, lent);
        let _ = mind::ipc::revoke(self.cap);
        read.map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("read: {:?}", e))?;
        let frame = idl::frame(CAMERA).map_err(|e| format!("the gateway does not answer: {:?}", e))?.map_err(|e| format!("frame: {:?}", e))?;
        let pixels = unsafe { core::slice::from_raw_parts(self.pages.as_slice().as_ptr() as *const u32, bytes / 4) };
        Ok((frame, pixels))
    }
}

// Where a frame goes: in a window scaled to fit it whole, its aspect kept; on a screen at its own size, clipped; centred
// either way. The source column and row of each place are worked out once a size.
struct Place { x0: usize, y0: usize, columns: Vec<usize>, rows: Vec<usize> }

fn place(screen: &Screen, width: usize, height: usize, fit: bool) -> Place {
    let (w, h) = if !fit { (width.min(screen.width), height.min(screen.height)) }
                 else if screen.width * height <= screen.height * width { (screen.width, (screen.width * height / width).max(1)) }
                 else { ((screen.height * width / height).max(1), screen.height) };
    Place { x0: (screen.width - w) / 2, y0: (screen.height - h) / 2, columns: (0..w).map(|x| x * width / w).collect(), rows: (0..h).map(|y| y * height / h).collect() }
}

// A frame drawn at its place: the nearest source pixel for each one, so at its own size it is copied unchanged.
fn show(screen: &Screen, place: &Place, pixels: &[u32], width: usize) {
    for (y, &row) in place.rows.iter().enumerate() {
        let line = &pixels[row * width..(row + 1) * width];
        for (x, &column) in place.columns.iter().enumerate() { screen.pixel(place.x0 + x, place.y0 + y, line[column]); }
    }
}

fn write_still(path: &str, pixels: &[u32], width: usize, height: usize) -> Result<usize, String> {
    let mut file = File::create(path).map_err(|e| format!("{}: {:?}", path, e))?;
    let mut out = Vec::with_capacity(bmp::file_bytes(width, height));
    out.extend_from_slice(&bmp::header(width, height));
    let mut row = alloc::vec![0u8; bmp::row_bytes(width)];
    for y in (0..height).rev() { let n = bmp::row(&pixels[y * width..(y + 1) * width], &mut row); out.extend_from_slice(&row[..n]); }
    file.write_at(0, &out).map_err(|e| format!("{}: {:?}", path, e))?;
    file.flush().map_err(|e| format!("{}: {:?}", path, e))?;
    Ok(out.len())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked { Nothing, Quit, Next, Mode(bool) }

// Esc or q: the stream is closed before the program ends; n or Tab: the next camera (158-APP-0147); m and Shift+m: the
// next and the earlier mode (158-APP-0152).
fn asked() -> Asked {
    let mut asked = Asked::Nothing;
    while let Some(key) = mind::input::read_key() {
        if key.is_escape() || key.char() == Some('q') { asked = Asked::Quit; }
        else if asked == Asked::Nothing && matches!(key.char(), Some('n' | '\t')) { asked = Asked::Next; }
        else if asked == Asked::Nothing && matches!(key.char(), Some('m' | 'M')) { asked = Asked::Mode(key.char() == Some('m')); }
    }
    asked
}

fn open(camera: usize, shape: Shape) -> mind::sys::Result<Result<(), idl::Error>> { idl::open(CAMERA, camera as u8, shape.width as u16, shape.height as u16, shape.rate) }

// The modes the gateway lists for `camera`; None from a gateway of video.wit 1.0, which rejects the call.
fn modes_of(camera: usize) -> Option<Vec<idl::Mode>> {
    match idl::modes(CAMERA, camera as u8) {
        Ok(Ok(list)) => Some(list.as_slice().to_vec()),
        Ok(Err(error)) => { mind::println!("[CAMERA] THE GATEWAY LISTS NO MODES FOR CAMERA {}: {:?}", camera, error); Some(Vec::new()) }
        Err(_) => None,
    }
}

// The cameras the gateway lists, the one shown, its modes and the one in use.
struct Cameras { list: mind::idl::codec::List<idl::Camera, 4>, current: usize, modes: Option<Vec<idl::Mode>>, mode: Option<usize>, mode_text: String }

impl Cameras {
    fn name(&self) -> &str { self.list.as_slice()[self.current].name.as_str() }
    fn title(&self) -> String {
        let title = pick::title(self.current, self.list.len(), self.name());
        if self.mode_text.is_empty() { title } else { format!("{title}, {}", self.mode_text) }
    }
    fn offered(&self) -> Vec<bool> { self.modes.iter().flatten().map(|m| m.offered).collect() }

    // After an open: what the gateway opened (video.wit 1.1's `opened`), in the log and the title.
    fn opened(&mut self, shape: Shape) {
        let mut line = format!("[CAMERA] OPENED {} {}X{} AT {}/S", self.name(), shape.width, shape.height, shape.rate);
        (self.mode, self.mode_text) = (None, String::new());
        if let Ok(Ok(o)) = idl::opened(CAMERA) {
            let count = self.modes.as_ref().map_or(0, Vec::len);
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
}

// The stream moved to the next camera, at the same size and rate; the one before again if the next does not open.
fn switch(cameras: &mut Cameras, shape: Shape) {
    let count = cameras.list.len();
    if count < 2 { mind::println!("[CAMERA] ONE CAMERA ONLY: {}", cameras.name()); return; }
    let before = cameras.current;
    let next = pick::next(before, count);
    let _ = idl::close(CAMERA);
    match open(next, shape) {
        Ok(Ok(())) => {
            cameras.current = next;
            mind::println!("[CAMERA] SWITCHED TO {} ({}/{})", cameras.name(), next + 1, count);
        }
        other => {
            let name = cameras.list.as_slice()[next].name.as_str();
            mind::println!("[CAMERA] {} DID NOT OPEN AT {}X{} {}/S ({:?}); BACK TO {}", name, shape.width, shape.height, shape.rate, other, cameras.name());
            let _ = open(before, shape);
        }
    }
    cameras.modes = modes_of(cameras.current);
    cameras.opened(shape);
}

// The stream moved to the next mode the gateway offers (the earlier one, with `forward` false), at its own size and
// rate, with a buffer of that size; the mode before again if it does not open. The new shape and buffer, or None.
fn step_mode(cameras: &mut Cameras, shape: Shape, forward: bool) -> Option<(Shape, Buffer)> {
    let Some(list) = cameras.modes.clone() else { mind::println!("[CAMERA] THE GATEWAY LISTS NO MODES (VIDEO.WIT 1.0)"); return None };
    let Some(next) = modes::step(&cameras.offered(), cameras.mode, forward) else {
        mind::println!("[CAMERA] ONE MODE ONLY: {} OFFERS {} OF {} MODES", cameras.name(), cameras.offered().iter().filter(|o| **o).count(), list.len());
        return None;
    };
    let m = list[next];
    let new = Shape { width: m.width as usize, height: m.height as usize, rate: m.rate.max(1) };
    let what = modes::describe(m.encoding as usize, m.width, m.height, m.rate);
    let Some(buffer) = Buffer::new(new.bytes()) else { mind::println!("[CAMERA] NO MEMORY FOR A FRAME OF MODE {}, {}", next, what); return None };
    let _ = idl::close(CAMERA);
    match open(cameras.current, new) {
        Ok(Ok(())) => { cameras.opened(new); Some((new, buffer)) }
        other => {
            mind::println!("[CAMERA] MODE {} ({}) DID NOT OPEN ({:?}); BACK TO {}X{} AT {}/S", next, what, other, shape.width, shape.height, shape.rate);
            let _ = open(cameras.current, shape);
            cameras.opened(shape);
            None
        }
    }
}

// A file cut before its index and final header were written (the power gone, the program killed) read again chunk by
// chunk and given both, cut to its last whole chunk; a whole file left as it is (205-APP-0196).
fn repair(path: &str) -> Result<String, String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let mut file = File::open_mode(path, MODE_WRITE).map_err(failed)?;
    let len = file.size();
    let mut head = alloc::vec![0u8; avi::header_len(Some(avi::Sound { rate: 1, channels: 1 })).min(len)];
    let got = file.read_at(0, &mut head).map_err(failed)?;
    let shape = avi::shape(&head[..got]).ok_or_else(|| format!("{}: not an AVI file that camera or record wrote", path))?;
    let mut error = None;
    let index = avi::scan(&shape, len, &mut |at, buffer| file.read_at(at, buffer).unwrap_or_else(|e| { error = Some(e); 0 }));
    if let Some(e) = error { return Err(failed(e)); }
    let table = index.index();
    let (frames, pictures) = (index.frames.len(), index.frames.iter().filter(|f| f.1 > 0).count());
    let sound = index.sound.map_or(String::new(), |s| format!(", {} SOUND BLOCKS ({} SAMPLES AT {} HZ)", index.blocks.len(), index.samples(), s.rate));
    let mut tail = alloc::vec![0u8; table.len()];
    if len == index.end() + table.len() && file.read_at(index.end(), &mut tail).map_err(failed)? == tail.len() && tail == table {
        return Ok(format!("WHOLE {}: {} FRAMES ({} PICTURES){}, {} BYTES; NOTHING TO REPAIR", path, frames, pictures, sound, len));
    }
    file.write_at(index.end(), &table).map_err(failed)?;
    file.write_at(0, &avi::header(shape.width, shape.height, shape.fps, &index, true)).map_err(failed)?;
    if len > index.end() + table.len() { file.truncate(index.end() + table.len()).map_err(failed)?; }
    file.flush().map_err(failed)?;
    Ok(format!("REPAIRED {}: {} FRAMES ({} PICTURES){}, THE CHUNKS WHOLE IN {} OF {} BYTES; {} BYTES WITH THE INDEX", path, frames, pictures, sound, index.end(), len, index.end() + table.len()))
}

fn fail(message: &str) -> ! { mind::println!("camera: {}", message); mind::process::exit_with(1) }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("camera — what a camera sees, through the video gateway (lent by the shell as it starts): on its screen or in a\nwindow, a still (BMP) or a recording (AVI, Motion JPEG). A green mark in the screen's corner shows a camera is on.\nUsage: camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-t seconds [-a] video.avi] | camera -f video.avi   (default: camera 0, 320x240 at 10 per second)\n-m: one of the camera's modes, at its own size and rate. n or Tab: the next camera. m, Shift+m: the next and the earlier mode. Esc or q: stop.\n-a: the microphone's sound in the recording. Esc or q ends a recording early, its file whole. -f: a recording cut before its end (the\npower gone, the program killed) given its index again, up to its last whole frame or sound block.");
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let options = match options(mind::process::args_str()) { Ok(o) => o, Err(e) => fail(&e) };
    if let Some(path) = &options.fix {
        match repair(path) { Ok(summary) => mind::println!("[CAMERA] {}", summary), Err(e) => fail(&e) }
        return;
    }
    if mind::dev::cap_info(SLOT_CAMERA).0 != CAP_KIND_ENDPOINT { fail("no camera was granted (start camera from the shell and allow it)") }
    let list = idl::cameras(CAMERA).unwrap_or_default();
    let current = match pick::chosen(options.camera, list.len()) { Ok(index) => index, Err(e) => fail(&e) };
    let mut cameras = Cameras { list, current, modes: modes_of(current), mode: None, mode_text: String::new() };
    // -m: that mode's own size and rate, in place of -z and -r.
    let shape = match options.mode {
        None => Shape { width: options.width, height: options.height, rate: options.rate },
        Some(asked) => {
            let Some(list) = cameras.modes.clone() else { fail("-m: the gateway lists no modes (video.wit 1.0)") };
            let m = match modes::chosen(asked, &cameras.offered(), current) { Ok(index) => list[index], Err(e) => fail(&e) };
            Shape { width: m.width as usize, height: m.height as usize, rate: m.rate.max(1) }
        }
    };
    match open(current, shape) {
        Ok(Ok(())) => {}
        Ok(Err(error)) => fail(&format!("cannot open {} at {}x{} {}/s: {:?}", cameras.name(), shape.width, shape.height, shape.rate, error)),
        Err(error) => fail(&format!("the gateway does not answer: {:?}", error)),
    }
    let Some(mut buffer) = Buffer::new(shape.bytes()) else { let _ = idl::close(CAMERA); fail("no memory for a frame") };
    let shown = mind::windowed::pixels(info, shape.width, shape.height, &cameras.title());
    let windowed = !core::ptr::eq(shown, info);
    cameras.opened(shape);
    let screen = Screen::new(shown);
    if let Some(screen) = &screen { screen.clear(0); }
    let result = run(&options, shape, &mut cameras, &mut buffer, screen, windowed);
    let _ = idl::close(CAMERA);
    if options.sound { let _ = mind::audio::record_stop(); }
    match result { Ok(summary) => mind::println!("[CAMERA] {}", summary), Err(e) => fail(&e) }
}

// Shows frames until Esc, or takes the still, or records; returns what it did.
// The microphone's capture beside a recording (-a, 205-APP-0196): its rate, the samples taken into blocks, the time it
// began on the monotonic clock, as the frames' times are, and what it gave.
struct Capture { rate: u32, blocks: sound::Blocks, began_ns: u64, last_ns: u64, chunks: usize, overflows: u32, after_us: Option<i64>, read: Vec<i16>, pcm: Vec<u8> }

impl Capture {
    fn start() -> Result<Self, String> {
        mind::audio::record_start().map_err(|e| format!("-a: the microphone cannot be opened ({:?}): no capture device, or another program records", e))?;
        let rate = mind::audio::info().map_or(48_000, |info| info.rate as u32);
        let now = mind::time::monotonic_ns();
        Ok(Self { rate, blocks: sound::Blocks::new(2), began_ns: now, last_ns: now, chunks: 0, overflows: 0, after_us: None, read: alloc::vec![0; 8192], pcm: Vec::new() })
    }

    // What the microphone gave since the last call, as whole blocks in `self.pcm`; the first call lines it up with the
    // first frame's time and limits it to the frames' length.
    fn gather(&mut self, first_us: u64, frames: u32, fps: u8) -> Result<(), String> {
        if self.after_us.is_none() {
            self.after_us = Some((self.began_ns / 1000) as i64 - first_us as i64);
            self.blocks.limit(frames as u64 * self.rate as u64 / fps.max(1) as u64);
            self.blocks.align(sound::offset(first_us, self.began_ns, self.rate), &mut self.pcm);
        }
        let mut lost_at = None;
        loop {
            let (got, overflow) = mind::audio::record_read(&mut self.read).map_err(|e| format!("-a: the microphone: {:?}", e))?;
            if overflow { self.overflows += 1; lost_at.get_or_insert(self.pcm.len()); }
            if got == 0 { break; }
            self.blocks.take(&self.read[..got], &mut self.pcm);
            self.last_ns = mind::time::monotonic_ns();
        }
        // The gateway dropped samples: as many as the clock says are missing, past what the device may hold unread
        // (20 ms), come back as silence where they were lost, so the sound after them keeps its time.
        if let Some(at) = lost_at {
            self.last_ns = mind::time::monotonic_ns();
            let behind = sound::behind(self.last_ns - self.began_ns, self.rate, self.blocks.read + self.blocks.lost, self.rate as u64 / 50);
            self.blocks.fill(behind, &mut self.pcm, at);
        }
        Ok(())
    }

    fn summary(&self) -> sound::Summary {
        sound::Summary { written: self.blocks.written, short: self.blocks.short(), lost: self.blocks.lost, rate: self.rate, chunks: self.chunks, overflows: self.overflows,
                         capture_after_frame_us: self.after_us.unwrap_or(0), drift_us: sound::drift_us(self.blocks.read + self.blocks.lost, self.rate, self.last_ns - self.began_ns) }
    }
}

// A recording under way: its file, its index, the frames it is to have, and the sound beside them.
struct Recording<'a> { file: File, index: Index, total: u32, path: &'a str, capture: Option<Capture> }

impl Recording<'_> {
    fn failed(&self, e: mind::fs::Error) -> String { format!("{}: {:?}", self.path, e) }

    // A chunk of a frame (`sound` false) or of sound written after those before it, padded to an even length.
    fn put(&mut self, sound: bool, data: &[u8]) -> Result<(), String> {
        let (at, chunk) = if sound { self.index.add_sound(data.len() as u32) } else { self.index.add(data.len() as u32) };
        let file = &mut self.file;
        let written = file.write_at(at, &chunk).and_then(|_| if data.is_empty() { Ok(0) } else { file.write_at(at + 8, data) })
            .and_then(|_| if data.len() % 2 == 1 { file.write_at(at + 8 + data.len(), &[0]) } else { Ok(0) });
        written.map(drop).map_err(|e| self.failed(e))
    }

    // What the microphone gave since the last read, written as one chunk.
    fn sound(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        let total = self.total;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.gather(first_us, total, fps)?;
        if capture.pcm.is_empty() { return Ok(()); }
        let pcm = core::mem::take(&mut capture.pcm);
        capture.chunks += 1;
        self.put(true, &pcm)?;
        if let Some(capture) = self.capture.as_mut() { capture.pcm = pcm; capture.pcm.clear(); }
        Ok(())
    }

    // The sound up to the end of the frames written: what the microphone still holds is read, for at most a second; what
    // it did not give by then the summary says.
    fn sound_to_end(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        self.sound(first_us, fps)?;
        let frames = self.index.frames.len() as u64;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.blocks.limit(frames * capture.rate as u64 / fps.max(1) as u64);
        let deadline = mind::time::monotonic_ns() + 1_000_000_000;
        while self.capture.as_ref().is_some_and(|c| c.blocks.short() > 0) && mind::time::monotonic_ns() < deadline {
            mind::time::sleep(10);
            self.sound(first_us, fps)?;
        }
        Ok(())
    }

    // The index after the chunks and the header that counts them: the file whole. Its length.
    fn finish(&mut self, width: usize, height: usize, fps: u8) -> Result<usize, String> {
        let table = self.index.index();
        self.file.write_at(self.index.end(), &table).map_err(|e| self.failed(e))?;
        self.file.write_at(0, &avi::header(width as u32, height as u32, fps as u32, &self.index, true)).map_err(|e| self.failed(e))?;
        self.file.flush().map_err(|e| self.failed(e))?;
        Ok(self.index.end() + table.len())
    }
}

fn run(options: &Options, mut shape: Shape, cameras: &mut Cameras, buffer: &mut Buffer, mut screen: Option<Screen>, windowed: bool) -> Result<String, String> {
    let (mut width, mut height) = (shape.width, shape.height);
    let mut at = screen.as_ref().map(|screen| place(screen, width, height, windowed));
    let mut bytes = shape.bytes();
    let mut recording = match &options.video {
        Some((seconds, path)) => {
            let capture = if options.sound { Some(Capture::start()?) } else { None };
            let index = capture.as_ref().map_or_else(Index::default, |c| Index::with_sound(avi::Sound { rate: c.rate, channels: 2 }));
            let mut file = File::create(path).map_err(|e| format!("{}: {:?}", path, e))?;
            file.write_at(0, &avi::header(width as u32, height as u32, shape.rate as u32, &index, false)).map_err(|e| format!("{}: {:?}", path, e))?;
            Some(Recording { file, index, total: *seconds * shape.rate as u32, path: path.as_str(), capture })
        }
        None => None,
    };
    let (encoder, mut rows, mut jpeg) = (Encoder::new(QUALITY), Rows::default(), Vec::new());
    // Frames come numbered at the rate; a reader that fell behind gets the latest one, so their times stay on the rate's
    // grid (start + (n - 1) / rate) whatever the reader's speed. A recording keeps camera time: a number it did not get
    // is the picture before it again (an empty chunk), as `record` keeps screen time.
    let mut period_us = 1_000_000 / shape.rate.max(1) as u64;
    let (mut first, mut last, mut on_grid, mut frames, mut pictures) = (None::<idl::Frame>, None::<idl::Frame>, true, 0u32, 0u32);
    loop {
        let (frame, pixels) = buffer.read(bytes)?;
        let start = *first.get_or_insert(frame);
        // The microphone is read before and after each slow step, a frame's showing and its encoding: the gateway
        // holds a third of a second or so (205-APP-0196).
        if let Some(rec) = recording.as_mut() { rec.sound(start.timestamp_us, shape.rate)?; }
        // A window the manager gave another size: the frame is scaled to it from now on (158).
        if let Some(resized) = mind::windowed::pixels_resized() {
            if let Some(new) = Screen::new(&resized) { new.clear(0); at = Some(place(&new, width, height, true)); screen = Some(new); }
        }
        // In a window the frame is published at once, or wm shows it only when something else redraws (158).
        if let (Some(screen), Some(at)) = (&screen, &at) { show(screen, at, pixels, width); mind::windowed::flush(); }
        if let Some(rec) = recording.as_mut() { rec.sound(start.timestamp_us, shape.rate)?; }
        on_grid &= last.is_none_or(|l| frame.sequence > l.sequence) && frame.timestamp_us - start.timestamp_us == (frame.sequence - start.sequence) as u64 * period_us;
        last = Some(frame);
        frames += 1;
        if let Some(path) = &options.still {
            let size = write_still(path, pixels, width, height)?;
            return Ok(format!("STILL {}: {}X{}, FRAME {}, {} BYTES", path, width, height, frame.sequence, size));
        }
        let quit = asked();
        if let Some(rec) = recording.as_mut() {
            // The numbers between the last picture and this one: the last picture again.
            while (rec.index.frames.len() as u32) < rec.total && start.sequence + rec.index.frames.len() as u32 != frame.sequence { rec.put(false, &[])?; }
            if (rec.index.frames.len() as u32) < rec.total {
                jpeg.clear();
                encoder.encode_again(pixels, None, width, height, width, &mut rows, &mut jpeg);
                rec.put(false, &jpeg)?;
                pictures += 1;
            }
            rec.sound(start.timestamp_us, shape.rate)?;
            // Esc or q ends it early, its file whole, as the full length would (205-APP-0196).
            let early = quit == Asked::Quit;
            if rec.index.frames.len() as u32 >= rec.total || early {
                rec.sound_to_end(start.timestamp_us, shape.rate)?;
                let length = rec.finish(width, height, shape.rate)?;
                let written = rec.index.frames.len() as u32;
                let sound = rec.capture.as_ref().map_or(String::new(), |c| format!("; {}", c.summary().line()));
                return Ok(format!("VIDEO {}: {} FRAMES ({} PICTURES){} {}X{} AT {}/S, SEQUENCE {}..{}, TIMESTAMPS {}, {} BYTES{}", rec.path, written, pictures,
                                  if early { format!(", ENDED EARLY OF {}", rec.total) } else { String::new() }, width, height, shape.rate,
                                  start.sequence, start.sequence + written.max(1) - 1, if on_grid { "ON THE RATE" } else { "OFF THE RATE" }, length, sound));
            }
        }
        match quit {
            Asked::Quit => return Ok(format!("SHOWN {} FRAMES", frames)),
            // Only while it shows: a still or a recording keeps its camera to the end.
            Asked::Next if options.still.is_none() && recording.is_none() => {
                switch(cameras, shape);
                (first, last) = (None, None);
            }
            // A mode of its own size: the frames' buffer, place and period follow (158-APP-0152).
            Asked::Mode(forward) if options.still.is_none() && recording.is_none() => {
                if let Some((new, fresh)) = step_mode(cameras, shape, forward) {
                    *buffer = fresh;
                    shape = new;
                    (width, height, bytes, period_us) = (new.width, new.height, new.bytes(), 1_000_000 / new.rate.max(1) as u64);
                    if let Some(screen) = &screen { screen.clear(0); at = Some(place(screen, width, height, windowed)); }
                    (first, last) = (None, None);
                }
            }
            _ => {}
        }
    }
}
