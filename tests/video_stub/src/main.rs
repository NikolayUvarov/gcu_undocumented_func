#![no_std]
#![no_main]
//! Test-only console program (QEMU `cameras` suite, 158-DRV-0082 and 0083): opens a camera of the video gateway through
//! the client the shell lends for REQUEST_CAMERA, reads its frames for a time and says what came: how many, their
//! numbers, their size, the mode the camera sends, and for a test pattern how far its counter runs ahead of the frame
//! numbers. It lists a camera's modes, and opens each offered one in turn. Never packaged into the normal OS; the
//! programs that show a camera are APP's (`camera`, `wm`).
//! Usage: videostub CAMERA SECONDS [WxH] [RATE]   (default 320x240 at 10 a second)
//!        videostub modes CAMERA
//!        videostub step CAMERA SECONDS            (each offered mode for SECONDS)
//!        videostub plain CAMERA SECONDS [WxH] [RATE]   (a camera whose pictures have one colour each: whether all of each is there, 158-DRV-0203)
//!        videostub follow CAMERA SECONDS          (another program's stream, video.wit 1.3; ends with it, 205-DRV-0166)
//!        videostub switch CAMERA OTHER TIMES SECONDS [WxH] [RATE]   (one program from one camera to the other and back)
use mind::abi::*;
use mind::idl::video as idl;
use mind::ipc::Endpoint;
use mind::mem::Pages;

mind::request!(REQUEST_CAMERA);

const CAMERA: Endpoint = Endpoint(SLOT_CAMERA);
const USAGE: &str = "usage: videostub CAMERA SECONDS [WxH] [RATE] | plain CAMERA SECONDS [WxH] [RATE] | modes CAMERA | step CAMERA SECONDS | follow CAMERA SECONDS | switch CAMERA OTHER TIMES SECONDS [WxH] [RATE]";

fn fail(message: core::fmt::Arguments) -> ! { mind::println!("VIDEO STUB: {}", message); mind::process::exit_with(1) }

// The last words of a read's arguments: seconds, an optional WxH and an optional rate.
fn options(words: &mut core::str::SplitWhitespace) -> Option<(u32, u16, u16, u8)> {
    let seconds = words.next()?.parse().ok()?;
    let (mut width, mut height, mut rate) = (320, 240, 10);
    if let Some(size) = words.next() { let (w, h) = size.split_once(['x', 'X'])?; (width, height) = (w.parse().ok()?, h.parse().ok()?); }
    if let Some(r) = words.next() { rate = r.parse().ok()?; }
    words.next().is_none().then_some((seconds, width, height, rate))
}

fn encoding(e: idl::Encoding) -> &'static str {
    match e { idl::Encoding::Yuy2 => "YUY2", idl::Encoding::Mjpeg => "MJPEG", idl::Encoding::Uncompressed => "UNCOMPRESSED", idl::Encoding::Synthetic => "SYNTHETIC" }
}

// What is looked for in each picture: a test pattern's counter, or that it has one colour throughout (158-DRV-0203).
#[derive(Clone, Copy, PartialEq)]
enum Look { Nothing, Pattern, Plain }
fn look(synthetic: bool) -> Look { if synthetic { Look::Pattern } else { Look::Nothing } }

// What the counters of a test pattern's frames said, or of plain pictures: those of one colour and not, how often the
// colour changed, and how many were redder than they were blue.
enum Counter { None, Ahead(u32), Differs, Plain { whole: u32, mixed: u32, changes: u32, red: u32 } }

impl core::fmt::Display for Counter {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self { Counter::None => Ok(()), Counter::Ahead(n) => write!(f, ", THE COUNTER {} AHEAD", n), Counter::Differs => write!(f, ", THE COUNTER OFF IN A FRAME"),
            Counter::Plain { whole, mixed, changes, red } => write!(f, ", {} OF ONE COLOUR, {} NOT, {} CHANGES, {} RED", whole, mixed, changes, red) }
    }
}

// What a stream gave: frames, the first and last numbers, the time to the first, the longest read after it (a picture
// that froze, 158-DRV-0082), when the first and the last came, and whether every frame had the size.
struct Got { frames: u32, first: u32, last: u32, first_ms: u64, elapsed_ms: u64, longest_ms: u64, shown_ns: (u64, u64), sized: bool, counter: Counter }

// The frame buffer the gateway writes into: shared once, lent for each read. One for the largest frame of a run, since
// a shared buffer stays the program's until it ends.
struct Buffer { pages: Pages, cap: usize }

fn buffer(bytes: usize) -> Buffer {
    let Some(pages) = Pages::new(bytes) else { fail(format_args!("NO MEMORY FOR A FRAME OF {} BYTES", bytes)) };
    let Ok(cap) = pages.share() else { fail(format_args!("THE FRAME BUFFER CANNOT BE SHARED")) };
    Buffer { pages, cap }
}

// Camera `camera` opened at `width` × `height` and `rate`, read for `seconds` into `into` and closed: what came, and the
// refusal that ended the reads sooner. Err: the open's refusal.
#[allow(clippy::too_many_arguments)]
fn stream(camera: u8, seconds: u32, width: u16, height: u16, rate: u8, look: Look, name: &str, into: &Buffer) -> Result<(Got, Option<idl::Error>), idl::Error> {
    let started = mind::time::monotonic_ns();
    match idl::open(CAMERA, camera, width, height, rate) {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(e) => fail(format_args!("THE GATEWAY DOES NOT ANSWER: {:?}", e)),
    }
    match idl::opened(CAMERA) {
        Ok(Ok(o)) => mind::println!("VIDEO STUB: OPENED CAMERA {} \"{}\" {}X{} AT {}/S: MODE {}, {} {}X{} AT {}/S{}", camera, name, width, height, rate,
            o.index, encoding(o.mode.encoding), o.mode.width, o.mode.height, o.mode.rate, if o.scaled { ", SCALED" } else { "" }),
        other => mind::println!("VIDEO STUB: OPENED CAMERA {} \"{}\" {}X{} AT {}/S; OPENED: {:?}", camera, name, width, height, rate, other),
    }
    let (mut got, ended) = frames(started, seconds, width, height, look, into);
    let _ = idl::close(CAMERA);
    got.elapsed_ms = (mind::time::monotonic_ns() - started) / 1_000_000;
    Ok((got, ended))
}

// The program's stream, or the one it follows, read into `into` until `seconds` after `started`: what came, and the
// gateway's refusal when a read ended it sooner.
fn frames(started: u64, seconds: u32, width: u16, height: u16, look: Look, into: &Buffer) -> (Got, Option<idl::Error>) {
    let bytes = width as usize * height as usize * 4;
    let (pages, cap) = (&into.pages, into.cap);
    let mut ended = None;
    let mut got = Got { frames: 0, first: 0, last: 0, first_ms: 0, elapsed_ms: 0, longest_ms: 0, shown_ns: (0, 0), sized: true, counter: Counter::None };
    let mut ahead = None::<Option<u32>>;
    let (mut whole, mut mixed, mut changes, mut red, mut colour) = (0, 0, 0, 0, None::<u32>);
    let until = started + seconds as u64 * 1_000_000_000;
    while mind::time::monotonic_ns() < until {
        let asked = mind::time::monotonic_ns();
        let lent = mind::ipc::mint(cap, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0);
        let read = lent.map(|lent| idl::read(CAMERA, bytes as u32, lent));
        let _ = mind::ipc::revoke(cap);
        let sequence = match read {
            Ok(Ok(Ok(sequence))) => sequence,
            Ok(Ok(Err(why))) => { ended = Some(why); break; }
            other => { let _ = idl::close(CAMERA); fail(format_args!("READ AFTER {} FRAMES: {:?}", got.frames, other)) }
        };
        let now = mind::time::monotonic_ns();
        if got.frames == 0 { (got.first, got.first_ms, got.shown_ns.0) = (sequence, (now - started) / 1_000_000, now); } else { got.longest_ms = got.longest_ms.max((now - asked) / 1_000_000); }
        got.shown_ns.1 = now;
        got.frames += 1;
        got.last = sequence;
        let frame = idl::frame(CAMERA).ok().and_then(|f| f.ok());
        got.sized &= frame.is_some_and(|f| f.width == width && f.height == height && f.bytes as usize == bytes);
        let pixels = unsafe { core::slice::from_raw_parts(pages.as_slice().as_ptr() as *const u32, bytes / 4) };
        if look == Look::Plain {
            if pixels.iter().all(|&p| p == pixels[0]) { whole += 1; } else { mixed += 1; }
            if colour.is_some_and(|c| c != pixels[0]) { changes += 1; }
            if pixels[0] >> 16 & 0xFF > pixels[0] & 0xFF { red += 1; }
            colour = Some(pixels[0]);
        } else if look == Look::Pattern {
            // The pattern's counter against the frame's number: the same offset in every frame, or None once it is not.
            let w = width as usize;
            let offset = mind::video::counter(w, height as usize, |x, y| pixels[y * w + x]).map(|c| c.wrapping_sub(sequence));
            ahead = Some(match ahead { None => offset, Some(seen) => seen.filter(|&s| offset == Some(s)) });
        }
    }
    got.elapsed_ms = (mind::time::monotonic_ns() - started) / 1_000_000;
    got.counter = match ahead { Some(Some(n)) => Counter::Ahead(n), Some(None) => Counter::Differs, None if look == Look::Plain => Counter::Plain { whole, mixed, changes, red }, None => Counter::None };
    (got, ended)
}

fn said(camera: u8, width: u16, height: u16, got: &Got) {
    mind::println!("VIDEO STUB: CAMERA {}: {} FRAMES IN {} MS, SEQUENCE {}..{}, FIRST AFTER {} MS, THE LONGEST READ {} MS, {}X{}{}{}", camera, got.frames, got.elapsed_ms, got.first, got.last,
        got.first_ms, got.longest_ms, width, height, if got.sized { "" } else { ", A FRAME OF ANOTHER SIZE" }, got.counter);
}

fn modes(camera: u8) -> mind::idl::codec::List<idl::Mode, 256> {
    match idl::modes(CAMERA, camera) {
        Ok(Ok(list)) => list,
        Ok(Err(e)) => fail(format_args!("MODES OF CAMERA {}: {:?}", camera, e)),
        Err(e) => fail(format_args!("MODES OF CAMERA {}: THE GATEWAY DOES NOT ANSWER: {:?}", camera, e)),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    if mind::dev::cap_info(SLOT_CAMERA).0 != CAP_KIND_ENDPOINT { fail(format_args!("NO CAMERA WAS LENT")) }
    let cameras = idl::cameras(CAMERA).unwrap_or_default();
    let mut words = args.split_whitespace();
    match words.next() {
        Some("modes") => {
            let Some(camera) = words.next().and_then(|w| w.parse().ok()) else { fail(format_args!("{}", USAGE)) };
            let list = modes(camera);
            for (i, m) in list.as_slice().iter().enumerate() {
                mind::println!("VIDEO STUB: MODE {}: {} {}X{} AT {}/S (INTERVAL {}){}", i, encoding(m.encoding), m.width, m.height, m.rate, m.interval, if m.offered { ", OFFERED" } else { "" });
            }
            mind::println!("VIDEO STUB: CAMERA {}: {} MODES, {} OFFERED", camera, list.len(), list.as_slice().iter().filter(|m| m.offered).count());
        }
        Some("follow") => {
            let (Some(camera), Some(seconds)) = (words.next().and_then(|w| w.parse::<u8>().ok()), words.next().and_then(|w| w.parse::<u32>().ok())) else { fail(format_args!("{}", USAGE)) };
            let started = mind::time::monotonic_ns();
            let f = match idl::follow(CAMERA, camera) {
                Ok(Ok(f)) => f,
                Ok(Err(e)) => fail(format_args!("FOLLOW CAMERA {}: {:?}", camera, e)),
                Err(e) => fail(format_args!("FOLLOW CAMERA {}: THE GATEWAY DOES NOT ANSWER: {:?}", camera, e)),
            };
            mind::println!("VIDEO STUB: FOLLOWS CAMERA {}: {}X{} AT {}/S, MODE {}", camera, f.width, f.height, f.rate, f.opened.index);
            let into = buffer(f.width as usize * f.height as usize * 4);
            let looks = look(cameras.as_slice().get(camera as usize).is_some_and(|c| c.synthetic));
            let (got, ended) = frames(started, seconds, f.width, f.height, looks, &into);
            said(camera, f.width, f.height, &got);
            match ended {
                Some(why) => mind::println!("VIDEO STUB: THE STREAM FOLLOWED ENDED: {:?}", why),
                None => mind::println!("VIDEO STUB: STOPPED FOLLOWING: {:?}", idl::close(CAMERA)),
            }
        }
        Some("step") => {
            let (Some(camera), Some(seconds)) = (words.next().and_then(|w| w.parse::<u8>().ok()), words.next().and_then(|w| w.parse::<u32>().ok())) else { fail(format_args!("{}", USAGE)) };
            let listed = cameras.as_slice().get(camera as usize).copied().unwrap_or_default();
            let (mut opened, mut refused, mut cut) = (0, 0, 0);
            let list = modes(camera);
            let largest = list.as_slice().iter().filter(|m| m.offered).map(|m| m.width as usize * m.height as usize * 4).max().unwrap_or(0);
            let into = buffer(largest.max(4096));
            for (i, m) in list.as_slice().iter().enumerate().filter(|(_, m)| m.offered) {
                match stream(camera, seconds, m.width, m.height, m.rate, look(listed.synthetic), listed.name.as_str(), &into) {
                    Ok((got, ended)) => {
                        opened += 1;
                        mind::println!("VIDEO STUB: MODE {}: {}X{} AT {}/S", i, m.width, m.height, m.rate);
                        said(camera, m.width, m.height, &got);
                        if let Some(why) = ended { cut += 1; mind::println!("VIDEO STUB: MODE {} ENDED AFTER {} FRAMES: {:?}", i, got.frames, why) }
                    }
                    Err(e) => { refused += 1; mind::println!("VIDEO STUB: MODE {}: {}X{} AT {}/S REFUSED: {:?}", i, m.width, m.height, m.rate, e) }
                }
            }
            mind::println!("VIDEO STUB: CAMERA {}: {} OFFERED MODES OPENED, {} REFUSED, {} ENDED BY A READ", camera, opened, refused, cut);
        }
        // One program shows one camera, then the other, as `camera`'s key does (158-DRV-0082): a refusal is told and it goes on.
        Some("switch") => {
            let mut number = || words.next().and_then(|w| w.parse::<u8>().ok());
            let (Some(one), Some(other), Some(times)) = (number(), number(), number()) else { fail(format_args!("{}", USAGE)) };
            let Some((seconds, width, height, rate)) = options(&mut words) else { fail(format_args!("{}", USAGE)) };
            let into = buffer(width as usize * height as usize * 4);
            let (mut shown, mut refused, mut dark, mut last) = (0, 0, 0u64, None::<u64>);
            for turn in 0..=times {
                let camera = if turn % 2 == 0 { one } else { other };
                let listed = cameras.as_slice().get(camera as usize).copied().unwrap_or_default();
                match stream(camera, seconds, width, height, rate, look(listed.synthetic), listed.name.as_str(), &into) {
                    Ok((got, ended)) => {
                        said(camera, width, height, &got);
                        shown += 1;
                        if got.frames > 0 { dark = dark.max(last.map_or(0, |l| (got.shown_ns.0 - l) / 1_000_000)); last = Some(got.shown_ns.1); }
                        if let Some(why) = ended { mind::println!("VIDEO STUB: CAMERA {} ENDED AFTER {} FRAMES: {:?}", camera, got.frames, why) }
                    }
                    Err(e) => { refused += 1; mind::println!("VIDEO STUB: CAMERA {} REFUSED: {:?}", camera, e) }
                }
            }
            mind::println!("VIDEO STUB: FROM CAMERA {} TO {} AND BACK, {} TIMES: {} STREAMS, {} REFUSED, AT MOST {} MS WITHOUT A PICTURE", one, other, times, shown, refused, dark);
        }
        first => {
            let plain = first == Some("plain");
            let camera = if plain { words.next() } else { first }.and_then(|w| w.parse::<u8>().ok());
            let (Some(camera), Some((seconds, width, height, rate))) = (camera, options(&mut words)) else { fail(format_args!("{}", USAGE)) };
            let listed = cameras.as_slice().get(camera as usize).copied();
            let name = listed.map(|c| c.name).unwrap_or_default();
            let into = buffer(width as usize * height as usize * 4);
            match stream(camera, seconds, width, height, rate, if plain { Look::Plain } else { look(listed.is_some_and(|c| c.synthetic)) }, name.as_str(), &into) {
                Ok((got, None)) => said(camera, width, height, &got),
                Ok((got, Some(why))) => fail(format_args!("READ AFTER {} FRAMES: {:?}", got.frames, why)),
                Err(e) => fail(format_args!("OPEN CAMERA {} {}X{} AT {}/S: {:?} ({} CAMERAS LISTED)", camera, width, height, rate, e, cameras.len())),
            }
        }
    }
    // A program's output goes with it: a shell's `logs` of a run in the background gets 3 s to read the last line.
    mind::time::sleep(3000);
    mind::process::exit_with(0)
}
