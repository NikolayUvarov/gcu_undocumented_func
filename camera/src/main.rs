#![no_std]
#![no_main]
// camera: what a camera sees (issue 158), through the video gateway's client the shell lends in SLOT_CAMERA once the
// user agreed (REQUEST_CAMERA). Started without a file it is an application with a shutter (app.rs, 267-APP-0282): photos
// into data/photos/, videos into data/videos/. With -s it takes a still as a BMP, with -t it records an AVI of Motion
// JPEG frames (as `record`, issue 093), with -a the microphone's sound beside them, with -g in segments named by a list
// (205-APP-0196); -f repairs a file cut before its end, -p finds a picture by its time and -x exports whole segments
// (repair.rs). While the stream is open the compositor shows the camera mark. -m picks one of the camera's modes
// (video.wit 1.1, 158-APP-0152), at its own size and rate; the mode in use is in the log and the title.
extern crate alloc;
mod app;
#[path = "../../shell/src/bmp.rs"]
mod bmp;
#[path = "../../play/src/buttons.rs"]
mod buttons;
#[path = "../../gallery/src/canvas.rs"]
#[allow(dead_code)]
mod canvas;
mod modes;
#[path = "../../rec/src/names.rs"]
#[allow(dead_code)]
mod names;
mod pick;
mod place;
mod recording;
mod repair;
mod segments;
mod shots;
mod sound;
mod stream;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_KIND_ENDPOINT, SLOT_CAMERA, SLOT_FILE};
use mind::fs::File;
use mind::gfx::Screen;
use mind::ipc::Endpoint;
use place::Place;
use recording::{Capture, Files, Film};
use stream::{Cameras, Shape};

mind::request!(REQUEST_CAMERA | REQUEST_FILES, more: more::MICROPHONE); // its videos have sound, as an application without -a too (205-KRN-0429, 267-APP-0282)

const QUALITY: u8 = 75;

struct Options {
    size: Option<(usize, usize)>, rate: Option<u8>, camera: u8, mode: Option<u16>, still: Option<String>, video: Option<(u32, String)>, sound: bool, fix: Option<String>,
    segment: Option<u32>, picture: Option<(String, u64, String)>, export: Option<(String, u64, u64, String)>,
}

const USAGE: &str = "usage: camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-g seconds] [-t seconds [-a] video.avi|list.lst]\n       \
                     camera -f video.avi|list.lst | camera -p list.lst ms still.bmp | camera -x list.lst from-ms to-ms part.lst";

fn options(args: &str) -> Result<Options, String> {
    let mut options = Options { size: None, rate: None, camera: 0, mode: None, still: None, video: None, sound: false, fix: None, segment: None, picture: None, export: None };
    let mut words = args.split_whitespace();
    let usage = || String::from(USAGE);
    while let Some(word) = words.next() {
        match word {
            "-z" => {
                let (w, h) = words.next().and_then(|s| s.split_once(['x', 'X'])).ok_or_else(usage)?;
                options.size = Some((w.parse().map_err(|_| usage())?, h.parse().map_err(|_| usage())?));
            }
            "-r" => options.rate = Some(words.next().and_then(|s| s.parse().ok()).ok_or_else(usage)?),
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

// A frame drawn on a program's own screen or window.
fn show(screen: &Screen, place: &Place, pixels: &[u32], width: usize) {
    for (y, &row) in place.rows.iter().enumerate() {
        let line = &pixels[row * width..(row + 1) * width];
        for (x, &column) in place.columns.iter().enumerate() { screen.pixel(place.x0 + x, place.y0 + y, line[column]); }
    }
}

// A picture as a 24-bit BMP file.
fn bmp_file(pixels: &[u32], width: usize, height: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(bmp::file_bytes(width, height));
    out.extend_from_slice(&bmp::header(width, height));
    let mut row = alloc::vec![0u8; bmp::row_bytes(width)];
    for y in (0..height).rev() { let n = bmp::row(&pixels[y * width..(y + 1) * width], &mut row); out.extend_from_slice(&row[..n]); }
    out
}

fn write_still(path: &str, pixels: &[u32], width: usize, height: usize) -> Result<usize, String> {
    let out = bmp_file(pixels, width, height);
    let mut file = File::create(path).map_err(|e| format!("{}: {:?}", path, e))?;
    file.write_at(0, &out).map_err(|e| format!("{}: {:?}", path, e))?;
    file.flush().map_err(|e| format!("{}: {:?}", path, e))?;
    Ok(out.len())
}

fn fail(message: &str) -> ! { mind::println!("camera: {}", message); mind::process::exit_with(1) }

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("camera — photos and videos of what a camera sees, through the video gateway (lent by the shell as it starts). A\ngreen mark in the screen's corner shows a camera is on.\nUsage: camera [-c n] [-m mode] [-z WxH] [-r fps]\nSpace, Enter or a press takes a photo into data/photos/ (JPEG, or BMP after F) or, after V, begins and ends a video in data/videos/ (AVI, Motion JPEG, with the microphone's sound; A leaves it out), each named by the date and time. T: the self-timer, 3 or 10 s. M, Shift+M: the next and the earlier size. N or Tab: the next camera. Esc: ends the video, then the program; Q: the program.\n       camera [-c n] [-m mode] [-z WxH] [-r fps] [-s still.bmp] [-g seconds] [-t seconds [-a] video.avi|list.lst]   (default: 320x240 at 10 per second)\n       camera -f video.avi|list.lst | camera -p list.lst ms still.bmp | camera -x list.lst from-ms to-ms part.lst\n-s: a still (BMP). -t: a recording (AVI, Motion JPEG). -m: one of the camera's modes, at its own size and rate.\n-a: the microphone's sound in the recording. Esc or q ends a recording early, its file whole. -f: a recording cut before its end (the\npower gone, the program killed) given its index again, up to its last whole frame or sound block.\n-g: the recording in segments of that many seconds (list-000.avi, list-001.avi, ...) named by the list, a line as each is whole;\n-f on a list repairs and lists the segments after its last line. -p: the picture at that time as a BMP. -x: the whole segments\nfrom one time to another copied under a list of their own.");
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT { mind::fs::use_endpoint(Endpoint(SLOT_FILE)); }
    let options = match options(mind::process::args_str()) { Ok(o) => o, Err(e) => fail(&e) };
    // What was recorded, read again: no camera is needed.
    let read_again = match (&options.fix, &options.picture, &options.export) {
        (Some(path), _, _) => Some(repair::repair_any(path)),
        (_, Some((list, ms, out)), _) => Some(repair::picture(list, *ms, out)),
        (_, _, Some((list, from, to, out))) => Some(repair::export(list, *from, *to, out)),
        _ => None,
    };
    if let Some(done) = read_again {
        match done { Ok(summary) => mind::println!("[CAMERA] {}", summary), Err(e) => fail(&e) }
        return;
    }
    if mind::dev::cap_info(SLOT_CAMERA).0 != CAP_KIND_ENDPOINT { fail("no camera was granted (start camera from the shell and allow it)") }
    let mut cameras = match Cameras::new(options.camera) { Ok(cameras) => cameras, Err(e) => fail(&e) };
    // -m: that mode's own size and rate, in place of -z and -r; None: nothing was asked for.
    let asked = match (options.mode, options.size, options.rate) {
        (Some(mode), _, _) => match modes::chosen(mode, &cameras.offered(), cameras.current) { Ok(index) => Some(Shape::of(&cameras.modes[index])), Err(e) => fail(&e) },
        (None, None, None) => None,
        (None, size, rate) => { let (width, height) = size.unwrap_or((320, 240)); Some(Shape { width, height, rate: rate.unwrap_or(10) }) }
    };
    let result = if options.still.is_none() && options.video.is_none() { app::run(info, &mut cameras, asked) } else { take(info, &options, &mut cameras, asked.unwrap_or(Shape { width: 320, height: 240, rate: 10 })) };
    stream::close();
    match result { Ok(summary) => mind::println!("[CAMERA] {}", summary), Err(e) => fail(&e) }
}

// Takes the still or the recording the command line asks for, shown meanwhile; returns what it did.
fn take(info: &'static BootInfo, options: &Options, cameras: &mut Cameras, shape: Shape) -> Result<String, String> {
    let (shape, mut buffer) = cameras.open(shape)?;
    let shown = mind::windowed::pixels(info, shape.width, shape.height, &cameras.title());
    let windowed = !core::ptr::eq(shown, info);
    cameras.opened(shape);
    let mut screen = Screen::new(shown);
    if let Some(screen) = &screen { screen.clear(0); }
    let mut at = screen.as_ref().map(|screen| Place::new((screen.width, screen.height), shape.width, shape.height, windowed));
    let mut capture = if options.sound { Some(Capture::start().map_err(|e| format!("-a: {}", e))?) } else { None };
    let mut film = None;
    loop {
        let (frame, pixels) = match (buffer.read(shape.bytes()), &film) {
            (Ok(read), _) => read,
            // The program whose stream is followed gave the camera back: what was recorded so far is a whole file.
            (Err(_), Some(_)) if cameras.followed => {
                mind::println!("[CAMERA] THE STREAM FOLLOWED ENDED");
                return film.take().map_or(Ok(String::new()), Film::end);
            }
            (Err(why), _) => return Err(why),
        };
        if let (None, Some((seconds, path))) = (&film, &options.video) {
            let files = match options.segment { Some(s) => Files::Listed(path.clone(), s * shape.rate.max(1) as u32), None => Files::One(path.clone()) };
            film = Some(Film::start(files, seconds * shape.rate as u32, shape, capture.take(), frame)?);
        }
        if let Some(film) = &mut film { film.sound()?; }
        // A window the manager gave another size: the frame is scaled to it from now on (158).
        if let Some(resized) = mind::windowed::pixels_resized() {
            if let Some(new) = Screen::new(&resized) { new.clear(0); at = Some(Place::new((new.width, new.height), shape.width, shape.height, true)); screen = Some(new); }
        }
        // In a window the frame is published at once, or wm shows it only when something else redraws (158).
        if let (Some(screen), Some(at)) = (&screen, &at) { show(screen, at, pixels, shape.width); mind::windowed::flush(); }
        if let Some(path) = &options.still {
            let size = write_still(path, pixels, shape.width, shape.height)?;
            return Ok(format!("STILL {}: {}X{}, FRAME {}, {} BYTES", path, shape.width, shape.height, frame.sequence, size));
        }
        let Some(filming) = &mut film else { continue };
        filming.sound()?;
        // Esc or q ends it early, its file whole, as the full length would (205-APP-0196).
        let mut early = false;
        while let Some(key) = mind::input::read_key() { early |= key.is_escape() || key.char() == Some('q'); }
        if filming.take(frame, pixels)? || early { return film.take().map_or(Ok(String::new()), Film::end); }
    }
}
