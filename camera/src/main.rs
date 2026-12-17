#![no_std]
#![no_main]
// camera: what a camera sees (issue 158), through the video gateway's client the shell lends in SLOT_CAMERA once the
// user agreed (REQUEST_CAMERA). It shows the stream on its screen (a window in wm), takes a still as a BMP, or records
// an AVI of Motion JPEG frames (as `record`, issue 093). While the stream is open the compositor shows the camera mark.
// The camera's modes (video.wit 1.1, 158-APP-0152): -m picks one, m and Shift+m step through those offered, each opened
// at its own size and rate; the mode in use is in the log and the title. A recording with -a has the microphone's sound
// beside the frames, Esc ends it early with its index, and -f repairs a file cut before its end (205-APP-0196). With -g
// it records in segments named by a list; -p finds a picture by its time and -x exports whole segments (segments.rs).
extern crate alloc;
#[path = "../../shell/src/bmp.rs"]
mod bmp;
mod modes;
mod pick;
mod segments;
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

struct Options {
    width: usize, height: usize, rate: u8, camera: u8, mode: Option<u16>, still: Option<String>, video: Option<(u32, String)>, sound: bool, fix: Option<String>,
    segment: Option<u32>, picture: Option<(String, u64, String)>, export: Option<(String, u64, u64, String)>,
}

const USAGE: &str = "usage: camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-g seconds] [-t seconds [-a] video.avi|list.lst]\n       \
                     camera -f video.avi|list.lst | camera -p list.lst ms still.bmp | camera -x list.lst from-ms to-ms part.lst";

// The stream's size and rate: as asked, or a mode's own.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shape { width: usize, height: usize, rate: u8 }

impl Shape { fn bytes(&self) -> usize { self.width * self.height * 4 } }

fn options(args: &str) -> Result<Options, String> {
    let mut options = Options { width: 320, height: 240, rate: 10, camera: 0, mode: None, still: None, video: None, sound: false, fix: None, segment: None, picture: None, export: None };
    let mut words = args.split_whitespace();
    let usage = || String::from(USAGE);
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
            "-g" => options.segment = Some(words.next().and_then(|s| s.parse().ok()).filter(|&s| s > 0).ok_or_else(usage)?),
            "-p" => {
                let list = String::from(words.next().ok_or_else(usage)?);
                let ms = words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?;
                options.picture = Some((list, ms, String::from(words.next().ok_or_else(usage)?)));
            }
            "-x" => {
                let list = String::from(words.next().ok_or_else(usage)?);
                let (from, to) = (words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?, words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?);
                options.export = Some((list, from, to, String::from(words.next().ok_or_else(usage)?)));
            }
            _ => return Err(usage()),
        }
    }
    if options.sound && options.video.is_none() { return Err(String::from("-a: sound only beside a recording (-t seconds video.avi)")); }
    if options.segment.is_some() && options.video.is_none() { return Err(String::from("-g: segments only of a recording (-g seconds -t seconds list.lst)")); }
    // -f, -p and -x read what was recorded: each alone.
    let alone = [options.fix.is_some(), options.picture.is_some(), options.export.is_some()].iter().filter(|&&b| b).count();
    if alone > 1 || alone == 1 && (options.video.is_some() || options.still.is_some()) { return Err(usage()); }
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
// A recording's file after `-f`: what it holds, its length, and where its whole chunks ended before the repair.
struct Repaired { frames: u32, pictures: usize, blocks: usize, samples: u32, rate: Option<u32>, len: usize, chunks: usize, was: usize, changed: bool }

impl Repaired {
    fn line(&self, path: &str) -> String {
        let sound = self.rate.map_or(String::new(), |rate| format!(", {} SOUND BLOCKS ({} SAMPLES AT {} HZ)", self.blocks, self.samples, rate));
        if !self.changed { return format!("WHOLE {}: {} FRAMES ({} PICTURES){}, {} BYTES; NOTHING TO REPAIR", path, self.frames, self.pictures, sound, self.len); }
        format!("REPAIRED {}: {} FRAMES ({} PICTURES){}, THE CHUNKS WHOLE IN {} OF {} BYTES; {} BYTES WITH THE INDEX", path, self.frames, self.pictures, sound, self.chunks, self.was, self.len)
    }
}

// An AVI this camera or `record` wrote: its shape and its chunks' index, read again chunk by chunk.
fn read_index(path: &str, file: &File) -> Result<(avi::Shape, Index), String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let mut head = alloc::vec![0u8; avi::header_len(Some(avi::Sound { rate: 1, channels: 1 })).min(file.size())];
    let got = file.read_at(0, &mut head).map_err(failed)?;
    let shape = avi::shape(&head[..got]).ok_or_else(|| format!("{}: not an AVI file that camera or record wrote", path))?;
    let mut error = None;
    let index = avi::scan(&shape, file.size(), &mut |at, buffer| file.read_at(at, buffer).unwrap_or_else(|e| { error = Some(e); 0 }));
    match error { Some(e) => Err(failed(e)), None => Ok((shape, index)) }
}

fn repair(path: &str) -> Result<Repaired, String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let mut file = File::open_mode(path, MODE_WRITE).map_err(failed)?;
    let len = file.size();
    let (shape, index) = read_index(path, &file)?;
    let table = index.index();
    let mut repaired = Repaired { frames: index.frames.len() as u32, pictures: index.frames.iter().filter(|f| f.1 > 0).count(), blocks: index.blocks.len(), samples: index.samples(),
                                  rate: index.sound.map(|s| s.rate), len, chunks: index.end(), was: len, changed: false };
    let mut tail = alloc::vec![0u8; table.len()];
    if len == index.end() + table.len() && file.read_at(index.end(), &mut tail).map_err(failed)? == tail.len() && tail == table { return Ok(repaired); }
    file.write_at(index.end(), &table).map_err(failed)?;
    file.write_at(0, &avi::header(shape.width, shape.height, shape.fps, &index, true)).map_err(failed)?;
    if len > index.end() + table.len() { file.truncate(index.end() + table.len()).map_err(failed)?; }
    file.flush().map_err(failed)?;
    (repaired.len, repaired.changed) = (index.end() + table.len(), true);
    Ok(repaired)
}

// A list of at most 1 MiB, read whole.
fn read_list(path: &str) -> Result<(String, segments::List), String> {
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let file = File::open(path).map_err(failed)?;
    if file.size() > 1 << 20 { return Err(format!("{}: larger than a recording list (1 MiB)", path)); }
    let mut bytes = alloc::vec![0u8; file.size()];
    let got = file.read_at(0, &mut bytes).map_err(failed)?;
    bytes.truncate(got);
    let text = String::from_utf8(bytes).map_err(|_| format!("{}: not a recording list ({} {})", path, segments::MAGIC, segments::VERSION))?;
    let list = segments::parse(&text).map_err(|e| format!("{}: {}", path, e))?;
    Ok((text, list))
}

// -f: an AVI given its index again, or a list whose recording was cut (the power gone, the program killed): a last line
// cut short is dropped, and the segments after its last line are repaired and listed in order, up to the first that is
// missing or holds no frame.
fn repair_any(path: &str) -> Result<String, String> {
    let mut magic = [0u8; 4];
    let _ = File::open(path).map_err(|e| format!("{}: {:?}", path, e))?.read_at(0, &mut magic);
    if &magic != b"MIND" { return repair(path).map(|r| r.line(path)); }
    let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
    let (text, mut list) = read_list(path)?;
    let mut file = File::open_mode(path, MODE_WRITE).map_err(failed)?;
    let cut = text.len() - list.whole;
    if cut > 0 { file.truncate(list.whole).map_err(failed)?; }
    let (listed, mut len, mut repaired, mut stop) = (list.segments.len(), list.whole, 0, String::new());
    loop {
        let segment = segments::segment_path(path, list.segments.len());
        if File::open(&segment).is_err() { break; }
        let r = match repair(&segment) { Ok(r) => r, Err(e) => { stop = format!("; {}", e); break; } };
        if r.frames == 0 { stop = format!("; {} HOLDS NO FRAME, NOT LISTED", segment); break; }
        repaired += r.changed as usize;
        let (first_frame, head) = (list.frames(), list.head);
        let first_sample = if head.rate > 0 { segments::sample_of(first_frame, head.rate, head.fps) } else { 0 };
        let line = segments::Segment { name: String::from(segments::file_name(&segment)), first_frame, frames: r.frames, first_sample, samples: r.samples as u64, bytes: r.len as u64 };
        len += file.write_at(len, line.line().as_bytes()).map_err(failed)?;
        list.segments.push(line);
    }
    file.flush().map_err(failed)?;
    let added = list.segments.len() - listed;
    if added == 0 && cut == 0 { return Ok(format!("WHOLE {}: {} SEGMENTS, {} FRAMES; NOTHING TO REPAIR{}", path, listed, list.frames(), stop)); }
    let dropped = if cut > 0 { format!(", A LINE CUT SHORT DROPPED ({} BYTES)", cut) } else { String::new() };
    Ok(format!("REPAIRED {}: {} SEGMENTS LISTED, {} ADDED ({} OF THEM REPAIRED){}, {} FRAMES{}", path, listed, added, repaired, dropped, list.frames(), stop))
}

// -p: the picture shown `ms` after the recording's start, found by the list and the segment's index, written as a BMP.
// An empty frame repeats the one before it, so the picture is the last one at or before that frame.
fn picture(path: &str, ms: u64, out: &str) -> Result<String, String> {
    let (_, list) = read_list(path)?;
    let (mut n, frame) = segments::at(&list, ms).ok_or_else(|| format!("{}: {} MS IS PAST ITS END ({} FRAMES AT {}/S)", path, ms, list.frames(), list.head.fps))?;
    let (asked, mut up_to) = (list.segments[n].first_frame + frame as u64, frame);
    loop {
        let segment = segments::beside(path, &list.segments[n].name);
        let file = File::open(&segment).map_err(|e| format!("{}: {:?}", segment, e))?;
        let (shape, index) = read_index(&segment, &file)?;
        if let Some(shown) = segments::picture_at(&index.frames, up_to) {
            let (offset, len) = index.frames[shown as usize];
            let mut jpeg = alloc::vec![0u8; len as usize];
            file.read_at(index.start() + offset as usize - 4 + 8, &mut jpeg).map_err(|e| format!("{}: {:?}", segment, e))?;
            let (width, height) = (shape.width as usize, shape.height as usize);
            let mut pixels = alloc::vec![0u32; width * height];
            let got = mind::jpegdec::decode(&jpeg, width.max(height), &mut |y, row| {
                let fit = width.min(row.len());
                if y < height { pixels[y * width..y * width + fit].copy_from_slice(&row[..fit]); }
            }).map_err(|e| format!("{} FRAME {}: {}", segment, shown, e))?;
            if got != (width, height) { return Err(format!("{} FRAME {}: {}X{}, NOT THE RECORDING'S {}X{}", segment, shown, got.0, got.1, width, height)); }
            let size = write_still(out, &pixels, width, height)?;
            let whole = list.segments[n].first_frame + shown as u64;
            return Ok(format!("PICTURE {} AT {} MS, FRAME {}: THE PICTURE OF FRAME {} ({} FRAME {}), {}X{}, {} JPEG BYTES; {} {} BYTES", path, ms, asked,
                              whole, list.segments[n].name, shown, width, height, len, out, size));
        }
        if n == 0 { return Err(format!("{}: no picture up to {} MS", path, ms)); }
        (n, up_to) = (n - 1, u32::MAX);
    }
}

// A file copied whole in pieces of 64 KiB; its length.
fn copy(from: &str, to: &str) -> Result<usize, String> {
    let source = File::open(from).map_err(|e| format!("{}: {:?}", from, e))?;
    let mut target = File::create(to).map_err(|e| format!("{}: {:?}", to, e))?;
    let mut piece = alloc::vec![0u8; 64 * 1024];
    let mut done = 0;
    while done < source.size() {
        let got = source.read_at(done, &mut piece).map_err(|e| format!("{}: {:?}", from, e))?;
        if got == 0 { break; }
        target.write_at(done, &piece[..got]).map_err(|e| format!("{}: {:?}", to, e))?;
        done += got;
    }
    target.flush().map_err(|e| format!("{}: {:?}", to, e))?;
    Ok(done)
}

// -x: the whole segments from `from` to `to` milliseconds copied beside `out` under its name, then their list written
// last, so that an export cut short lists nothing it did not copy.
fn export(path: &str, from: u64, to: u64, out: &str) -> Result<String, String> {
    let (_, list) = read_list(path)?;
    let range = segments::covering(&list, from, to);
    if range.is_empty() { return Err(format!("{}: no segment from {} MS to {} MS ({} FRAMES AT {}/S)", path, from, to, list.frames(), list.head.fps)); }
    let part = segments::export(&list, range.clone(), out);
    let mut bytes = 0;
    for (old, new) in list.segments[range.clone()].iter().zip(&part.segments) { bytes += copy(&segments::beside(path, &old.name), &segments::beside(out, &new.name))?; }
    let mut file = File::create(out).map_err(|e| format!("{}: {:?}", out, e))?;
    file.write_at(0, part.text().as_bytes()).map_err(|e| format!("{}: {:?}", out, e))?;
    file.flush().map_err(|e| format!("{}: {:?}", out, e))?;
    let (first, last) = (&list.segments[range.start], &list.segments[range.end - 1]);
    let ms = |frame: u64| frame * 1000 / list.head.fps as u64;
    Ok(format!("EXPORTED {} FROM {} MS TO {} MS: {} SEGMENTS ({} TO {}), FRAMES {} TO {} ({} MS TO {} MS, WHOLE SEGMENTS), {} BYTES; LISTED IN {}", path, from, to,
               part.segments.len(), first.name, last.name, first.first_frame, last.first_frame + last.frames as u64 - 1, ms(first.first_frame),
               ms(last.first_frame + last.frames as u64), bytes, out))
}

fn fail(message: &str) -> ! { mind::println!("camera: {}", message); mind::process::exit_with(1) }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("camera — what a camera sees, through the video gateway (lent by the shell as it starts): on its screen or in a\nwindow, a still (BMP) or a recording (AVI, Motion JPEG). A green mark in the screen's corner shows a camera is on.\nUsage: camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-g seconds] [-t seconds [-a] video.avi|list.lst]   (default: camera 0, 320x240 at 10 per second)\n       camera -f video.avi|list.lst | camera -p list.lst ms still.bmp | camera -x list.lst from-ms to-ms part.lst\n-m: one of the camera's modes, at its own size and rate. n or Tab: the next camera. m, Shift+m: the next and the earlier mode. Esc or q: stop.\n-a: the microphone's sound in the recording. Esc or q ends a recording early, its file whole. -f: a recording cut before its end (the\npower gone, the program killed) given its index again, up to its last whole frame or sound block.\n-g: the recording in segments of that many seconds (list-000.avi, list-001.avi, ...) named by the list, a line as each is whole;\n-f on a list repairs and lists the segments after its last line. -p: the picture at that time as a BMP. -x: the whole segments\nfrom one time to another copied under a list of their own.");
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let options = match options(mind::process::args_str()) { Ok(o) => o, Err(e) => fail(&e) };
    // What was recorded, read again: no camera is needed.
    let read_again = match (&options.fix, &options.picture, &options.export) {
        (Some(path), _, _) => Some(repair_any(path)),
        (_, Some((list, ms, out)), _) => Some(picture(list, *ms, out)),
        (_, _, Some((list, from, to, out))) => Some(export(list, *from, *to, out)),
        _ => None,
    };
    if let Some(done) = read_again {
        match done { Ok(summary) => mind::println!("[CAMERA] {}", summary), Err(e) => fail(&e) }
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
            // A read short of the buffer emptied what the gateway held: a microphone that never pauses cannot keep
            // the frames waiting.
            if got < self.read.len() { break; }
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
                         capture_after_frame_us: self.after_us.unwrap_or(0), drift_us: sound::drift_us(self.blocks.read + self.blocks.lost, self.rate, self.last_ns - self.began_ns),
                         over_us: (self.last_ns - self.began_ns) / 1000 }
    }
}

// One file of a recording: all of it, or with -g a segment, and its first frame in the whole recording.
struct Part { file: File, index: Index, path: String, first_frame: u64 }

impl Part {
    fn failed(&self, e: mind::fs::Error) -> String { format!("{}: {:?}", self.path, e) }

    // A chunk of a frame (`sound` false) or of sound written after those before it, padded to an even length.
    fn put(&mut self, sound: bool, data: &[u8]) -> Result<(), String> {
        let (at, chunk) = if sound { self.index.add_sound(data.len() as u32) } else { self.index.add(data.len() as u32) };
        let file = &mut self.file;
        let written = file.write_at(at, &chunk).and_then(|_| if data.is_empty() { Ok(0) } else { file.write_at(at + 8, data) })
            .and_then(|_| if data.len() % 2 == 1 { file.write_at(at + 8 + data.len(), &[0]) } else { Ok(0) });
        written.map(drop).map_err(|e| self.failed(e))
    }

    // The index after the chunks and the header that counts them: the file whole. Its length.
    fn finish(&mut self, shape: Shape) -> Result<usize, String> {
        let table = self.index.index();
        self.file.write_at(self.index.end(), &table).map_err(|e| self.failed(e))?;
        self.file.write_at(0, &avi::header(shape.width as u32, shape.height as u32, shape.rate as u32, &self.index, true)).map_err(|e| self.failed(e))?;
        self.file.flush().map_err(|e| self.failed(e))?;
        Ok(self.index.end() + table.len())
    }
}

// A recording under way: the frames it is to have, the sound beside them, and its files. With -g a segment holds
// `segment` frames and the sound of their time, which comes after them, so the segment before stays open until its
// sound has come; then it is whole and its line goes to the list.
struct Recording<'a> { parts: Vec<Part>, total: u32, path: &'a str, capture: Option<Capture>, shape: Shape, segment: Option<u32>, list: Option<(File, usize)>, made: usize, bytes: usize }

impl<'a> Recording<'a> {
    fn start(path: &'a str, seconds: u32, shape: Shape, sound: bool, segment_seconds: Option<u32>) -> Result<Self, String> {
        let capture = if sound { Some(Capture::start()?) } else { None };
        let segment = segment_seconds.map(|s| s * shape.rate.max(1) as u32);
        let mut recording = Recording { parts: Vec::new(), total: seconds * shape.rate as u32, path, capture, shape, segment, list: None, made: 0, bytes: 0 };
        if segment.is_some() {
            let failed = |e: mind::fs::Error| format!("{}: {:?}", path, e);
            let (rate, channels) = recording.capture.as_ref().map_or((0, 0), |c| (c.rate, 2));
            let head = segments::Head { width: shape.width as u32, height: shape.height as u32, fps: shape.rate.max(1) as u32, rate, channels }.line();
            let mut list = File::create(path).map_err(failed)?;
            list.write_at(0, head.as_bytes()).map_err(failed)?;
            list.flush().map_err(failed)?;
            recording.list = Some((list, head.len()));
        }
        recording.open(0)?;
        Ok(recording)
    }

    // The frames written in all.
    fn written(&self) -> u32 { self.parts.last().map_or(0, |p| p.first_frame as u32 + p.index.frames.len() as u32) }

    // The next file, its header first with the counts it has.
    fn open(&mut self, first_frame: u64) -> Result<(), String> {
        let path = if self.segment.is_some() { segments::segment_path(self.path, self.made) } else { String::from(self.path) };
        let index = self.capture.as_ref().map_or_else(Index::default, |c| Index::with_sound(avi::Sound { rate: c.rate, channels: 2 }));
        let mut file = File::create(&path).map_err(|e| format!("{}: {:?}", path, e))?;
        file.write_at(0, &avi::header(self.shape.width as u32, self.shape.height as u32, self.shape.rate as u32, &index, false)).map_err(|e| format!("{}: {:?}", path, e))?;
        self.made += 1;
        self.parts.push(Part { file, index, path, first_frame });
        Ok(())
    }

    // A frame's chunk (empty: the picture before it again), in a new segment once the last one has its frames.
    fn frame(&mut self, data: &[u8]) -> Result<(), String> {
        let next = match (self.segment, self.parts.last()) { (Some(n), Some(last)) if last.index.frames.len() as u32 >= n => Some(last.first_frame + n as u64), _ => None };
        if let Some(first_frame) = next {
            self.open(first_frame)?;
            self.settle()?;
        }
        match self.parts.last_mut() { Some(part) => part.put(false, data), None => Err(format!("{}: no file open", self.path)) }
    }

    // Where part `i`'s sound ends, in samples of the whole recording: where the next part's first frame begins, the
    // last segment's included, which the sound can reach before its frames do.
    fn sound_end(&self, i: usize) -> u64 {
        let next = match (self.parts.get(i + 1), self.parts.get(i), self.segment) {
            (Some(next), _, _) => next.first_frame,
            (None, Some(last), Some(n)) => last.first_frame + n as u64,
            _ => return u64::MAX,
        };
        self.capture.as_ref().map_or(u64::MAX, |capture| segments::sample_of(next, capture.rate, self.shape.rate as u32))
    }

    // What the microphone gave since the last read: each open file gets the samples of its own frames' time, one chunk
    // a read; samples past the last open segment wait for the next one.
    fn sound(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        let total = self.total;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.gather(first_us, total, fps)?;
        if capture.pcm.is_empty() { return Ok(()); }
        let pcm = core::mem::take(&mut capture.pcm);
        // The samples held are the last ones written: where the first of them is in the whole recording.
        let at = capture.blocks.written - (pcm.len() / 4) as u64;
        let ends: Vec<u64> = (0..self.parts.len()).map(|i| self.sound_end(i)).collect();
        let (mut used, mut chunks) = (0, 0);
        for (i, take) in segments::shares(at, (pcm.len() / 4) as u64, &ends).into_iter().enumerate() {
            if take == 0 { continue; }
            self.parts[i].put(true, &pcm[used..used + take as usize * 4])?;
            (used, chunks) = (used + take as usize * 4, chunks + 1);
        }
        if let Some(capture) = self.capture.as_mut() { capture.chunks += chunks; capture.pcm = pcm; capture.pcm.drain(..used); }
        self.settle()
    }

    // The parts before the last whose sound has come up to their end are whole: closed and listed.
    fn settle(&mut self) -> Result<(), String> {
        while self.parts.len() > 1 && self.capture.as_ref().is_none_or(|c| c.blocks.written >= self.sound_end(0)) {
            let part = self.parts.remove(0);
            self.close(part)?;
        }
        Ok(())
    }

    // A part made whole; with -g its line added to the list, which is flushed, so a cut after it keeps it.
    fn close(&mut self, mut part: Part) -> Result<(), String> {
        let length = part.finish(self.shape)?;
        self.bytes += length;
        let Some((list, len)) = self.list.as_mut() else { return Ok(()) };
        let rate = self.capture.as_ref().map_or(0, |c| c.rate);
        let line = segments::Segment {
            name: String::from(segments::file_name(&part.path)), first_frame: part.first_frame, frames: part.index.frames.len() as u32,
            first_sample: if rate > 0 { segments::sample_of(part.first_frame, rate, self.shape.rate as u32) } else { 0 }, samples: part.index.samples() as u64, bytes: length as u64,
        }.line();
        *len += list.write_at(*len, line.as_bytes()).map_err(|e| format!("{}: {:?}", self.path, e))?;
        list.flush().map_err(|e| format!("{}: {:?}", self.path, e))
    }

    // The sound up to the end of the frames written: what the microphone still holds is read, for at most a second; what
    // it did not give by then the summary says.
    fn sound_to_end(&mut self, first_us: u64, fps: u8) -> Result<(), String> {
        self.sound(first_us, fps)?;
        let frames = self.written() as u64;
        let Some(capture) = self.capture.as_mut() else { return Ok(()) };
        capture.blocks.limit(frames * capture.rate as u64 / fps.max(1) as u64);
        let deadline = mind::time::monotonic_ns() + 1_000_000_000;
        while self.capture.as_ref().is_some_and(|c| c.blocks.short() > 0) && mind::time::monotonic_ns() < deadline {
            mind::time::sleep(10);
            self.sound(first_us, fps)?;
        }
        Ok(())
    }

    // Every open part made whole: the bytes of all of them.
    fn finish(&mut self) -> Result<usize, String> {
        while !self.parts.is_empty() {
            let part = self.parts.remove(0);
            self.close(part)?;
        }
        Ok(self.bytes)
    }
}

fn run(options: &Options, mut shape: Shape, cameras: &mut Cameras, buffer: &mut Buffer, mut screen: Option<Screen>, windowed: bool) -> Result<String, String> {
    let (mut width, mut height) = (shape.width, shape.height);
    let mut at = screen.as_ref().map(|screen| place(screen, width, height, windowed));
    let mut bytes = shape.bytes();
    let mut recording = match &options.video {
        Some((seconds, path)) => Some(Recording::start(path, *seconds, shape, options.sound, options.segment)?),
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
            while rec.written() < rec.total && start.sequence + rec.written() != frame.sequence { rec.frame(&[])?; }
            if rec.written() < rec.total {
                jpeg.clear();
                encoder.encode_again(pixels, None, width, height, width, &mut rows, &mut jpeg);
                rec.frame(&jpeg)?;
                pictures += 1;
            }
            rec.sound(start.timestamp_us, shape.rate)?;
            // Esc or q ends it early, its file whole, as the full length would (205-APP-0196).
            let early = quit == Asked::Quit;
            if rec.written() >= rec.total || early {
                rec.sound_to_end(start.timestamp_us, shape.rate)?;
                let written = rec.written();
                let length = rec.finish()?;
                let sound = rec.capture.as_ref().map_or(String::new(), |c| format!("; {}", c.summary().line()));
                let segmented = rec.segment.map_or(String::new(), |n| format!(" IN {} SEGMENTS OF {} FRAMES", rec.made, n));
                return Ok(format!("VIDEO {}: {} FRAMES ({} PICTURES){} {}X{} AT {}/S, SEQUENCE {}..{}, TIMESTAMPS {}, {} BYTES{}{}", rec.path, written, pictures,
                                  if early { format!(", ENDED EARLY OF {}", rec.total) } else { String::new() }, width, height, shape.rate,
                                  start.sequence, start.sequence + written.max(1) - 1, if on_grid { "ON THE RATE" } else { "OFF THE RATE" }, length, segmented, sound));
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
