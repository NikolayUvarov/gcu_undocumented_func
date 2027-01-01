#![no_std]
#![no_main]
extern crate alloc;
// Ring 3 video gateway (issue 158): serves idl/video.wit. Its only client is the shell's, which lends it to a program
// started for a camera (REQUEST_CAMERA, MC-11.4). A camera has one owner at a time. Every open and close is logged with
// who asked, and while a stream is open the compositor shows the camera mark (display.wit `camera`), which no program
// can hide. The cameras: a USB video class camera through usb_host (mind::uvc; its YUY2 frames scaled to the size asked
// for), then the synthetic test pattern of mind::video when the boot disk asks for it with `video/synthetic` (two when
// it begins with `2`). Every USB camera is listed, by its handle's order (158-DRV-0072), and each has a stream of its
// own: two programs show two cameras at once, and a program's `open` of another camera switches it (158-DRV-0082). A
// Motion JPEG frame is decoded by the board's video engine where init gave a client of it (205-DRV-0186), else by a thread
// beside this loop (158-DRV-0203).
mod beside;
mod choices;
mod engine;
mod trust;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{BootInfo, CAP_GRANT, CAP_KIND_ENDPOINT, CAP_READ, CAP_WRITE, ERR_TIMEOUT, SLOT_DEV0};
use mind::idl::codec::Text;
use mind::idl::{display, video as idl, wire};
use mind::ipc::Endpoint;
use mind::mem::{Mapping, Pages};
use mind::usb::{Host, Interface, BULK_MAX, BULK_STREAM_BYTES, CONTROL_MAX};
use mind::jpegdec;
use mind::{uvc, video};
use choices::Key;

const RECEIVED_CAP: usize = 9;
const DISPLAY: Endpoint = Endpoint(SLOT_DEV0); // the compositor's client, for the camera mark
const USB: Endpoint = Endpoint(mind::usb::SLOT_VIDEO); // usb_host's client for video class interfaces
const MARK_MS: usize = 500; // the mark's heartbeat while a stream is open (the compositor keeps it 1.5 s)
const PUMP_MS: u32 = 5; // a camera's packets are taken this often while its stream is open (a tick, in practice)
const PICTURE: Endpoint = Endpoint(mind::nodes::SLOT_PICTURE); // the video engine's client, where the board has one
const USB_BUFFER: usize = 512 * 1024;
/// The phases of the gateway's loop timed for a stream's log (205-DRV-0157): the compositor's mark, the pumps, the
/// waiting reads, the receive's wait, a request's handling.
const PHASES: usize = 5;
const PHASE_NAMES: [&str; PHASES] = ["MARK", "PUMPS", "READS", "WAIT", "REQUEST"];
const MARK: usize = 0;
const PUMPS: usize = 1;
const READS: usize = 2;
const WAIT: usize = 3;
const REQUEST: usize = 4;
const LOOK_MS: usize = 2000; // a missing camera is looked for again at most this often
const WIDEST: u16 = 640; // the size a camera is offered at: its largest YUY2 frame up to this width
const FIRST_MS: u64 = 5000; // the wait for a camera's first good frame, and later for the next one
const LISTED: usize = 4; // video.wit's list of cameras, the test pattern among them
const LISTED_MODES: usize = 256; // video.wit 1.1's list of a camera's modes
const DESCRIBED: usize = 72; // a configuration descriptor's bytes a log line
const NO_MODE: u16 = 0xFFFF; // `opened`'s index for a pattern drawn at a size none of its modes has
const BAND_ROWS: usize = 64; // a frame's rows converted between two pumps
const CLAIMED: usize = 16; // the interfaces one look claims: a camera has a control and a streaming one, some more
const BULK_ROUND_NS: u64 = 20_000_000; // a bulk camera's transfers are taken this long at most a pump

// A UVC camera (its control interface stays claimed): the streaming interface's handle, what its descriptors say, its
// name, what `cameras` says it gives, and its modes as `modes` lists them (158-DRV-0083), each with the probe's indexes.
// `settle`: a bulk camera's stop after its stream closed, and its settling (158-DRV-0082); `halt_ms`: its last clear-halt's
// time, for the log; `attach`: the client's attach count it was claimed under (a later one means usb_host started again). `speed`: usb_host's.
struct Camera { control: u32, streaming: u32, info: uvc::Camera, name: Text<24>, offered: (u16, u16, u8), modes: Vec<(uvc::Mode, idl::Mode)>, settle: choices::Settle, halt_ms: u32, attach: u32, speed: u8 }

// A camera's open stream: the camera (its streaming handle), the frame size it sends, the frames assembled from its
// packets (or bulk transfers), and counts for the log.
struct Live {
    camera: u32, size: uvc::FrameSize, assembler: uvc::Assembler, bulk: Option<uvc::Bulk>, endpoint: u8, setting: u8, interval_ns: u64,
    packets: u64, bytes: u64, damaged: u64, header: [u8; 12], header_len: usize, bits: (u8, u8), given: u32, good_ns: u64, opened_ns: u64,
    // Its camera went (or usb_host restarted): no more packets are asked for, and its reader gets not-found.
    gone: bool,
    // A bulk camera's endpoint kept polled by usb_host (usb.wit 1.6, on EHCI 1.7), its transfers taken without waiting; else read
    // by waiting transfers (EHCI). Its pumps, and the longest time between two, for the log (158-DRV-0082).
    streamed: bool, pumps: u64, pumped_ns: u64, longest_gap_ns: u64,
    // Where the gateway's loop spent its longest turns while the stream was open, by phase (Phase), and the most bytes
    // one pump took from usb_host's queue (USB_BUFFER at most): where a gap between pumps comes from (205-DRV-0157).
    phases: [u64; PHASES], most_taken: usize,
    // The frame being converted for its reader: a copy, since a pump meanwhile may end the next one (158-DRV-0083).
    // `flight`: it is with the video engine, which holds another beside it (205-DRV-0202), or with a thread, whose picture
    // is made in `spare`, pages that then change places with the stream's (158-DRV-0203).
    copy: Vec<u8>, flight: Option<Flight>, spare: Option<Pages>,
    // The time its probe and commit took, which a camera reset a moment before answers late (158-DRV-0082).
    probe_ms: u32,
    // A Motion JPEG stream (158-DRV-0084): frames decoded and dropped, the decodes' time in all and at most, when one last
    // decoded, why the first was dropped, and whether the picture holds a dropped frame's rows.
    // `trust`: what the video engine did of them, and whether it is still asked (205-DRV-0186). `here`: how many of them the
    // gateway's loop decoded, for want of a thread or memory (158-DRV-0203).
    mjpeg: bool, trust: trust::Trust, decoded: u32, here: u32, dropped: u32, decode_ns: u64, longest_decode_ns: u64, decoded_ns: u64, why: &'static str, torn: bool,
    // The streaming interface's number; the camera's error codes asked after frames it marked in error, by code (8: a
    // reserved one, 9: not answered), and the count of such frames when last asked (158-DRV-0082).
    interface: u16, codes: [u32; 10], asked_at: u32,
}

// A frame that becomes a picture elsewhere: where, the read's frame number and time, and the gateway's own time for it.
#[derive(Clone, Copy)]
struct Flight { with: With, due: (u32, u64), spent_ns: u64 }
// The video engine, by the picture's number there, or a thread of the gateway's, by the job's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum With { Engine(u32), Thread(u32) }

// A camera's error codes asked at most this often a stream: each ask is a control transfer while it streams.
const ERROR_ASKS: u32 = 8;
// VS_STREAM_ERROR_CODE_CONTROL's codes (UVC 1.5, 4.3.1.7), and the two that are not.
const ERROR_CODES: [&str; 10] = ["NO ERROR", "PROTECTED CONTENT", "INPUT BUFFER UNDERRUN", "DATA DISCONTINUITY", "OUTPUT BUFFER UNDERRUN",
    "OUTPUT BUFFER OVERRUN", "FORMAT CHANGE", "STILL IMAGE CAPTURE ERROR", "A RESERVED CODE", "NOT ANSWERED"];

// The test pattern has a number: `video/synthetic` may ask for two, so the tests have two cameras to open at once.
enum Source { Pattern(u8), Camera(Live) }

impl Source {
    fn gone(&self) -> bool { matches!(self, Source::Camera(live) if live.gone) }
}

// `opened`: what `opened` answers its owner (video.wit 1.1). `answers`, `answered_ns`, `apart_ns`: the reads answered, the
// last one's time, and the longest time between two: a picture that froze shows there (158-DRV-0082).
// `readers`: the owner first, then its followers (video.wit 1.3); `made`: the frame in `frame`'s pixels, given to each once.
struct Stream { owner: u64, width: usize, height: usize, rate: u8, start_ns: u64, sequence: u32, frame: Pages, made: Option<idl::Frame>, source: Source, opened: idl::Opened,
    readers: Vec<Reader> }

// One program's place in a stream: the last frame it was given (`last`, numbered `seen`), and its reads for the log.
struct Reader { pid: u64, seen: u32, last: Option<idl::Frame>, answers: u32, answered_ns: u64, apart_ns: u64 }

impl Reader { fn new(pid: u64) -> Self { Reader { pid, seen: 0, last: None, answers: 0, answered_ns: 0, apart_ns: 0 } } }

// The stream `pid` reads and its place among the readers (0: its owner).
fn seat(streams: &[Stream], pid: u64) -> Option<(usize, usize)> {
    streams.iter().enumerate().find_map(|(i, s)| s.readers.iter().position(|r| r.pid == pid).map(|r| (i, r)))
}

// `engine`: the board's decoder of Motion JPEG frames, beside the USB they come by. `flights`: the pictures it holds, the first
// one to be taken first; `full`: it had no room for a second beside that one. `beside`: the threads that decode the others.
struct Usb { host: Option<Host>, cameras: Vec<Camera>, looked: usize, engine: Option<engine::Engine>, flights: Vec<u32>, full: bool, beside: beside::Threads }
const FLIGHTS: usize = 2;

// An open that waits for its camera to finish its stop and settle (158-DRV-0082): its answer deferred, so the gateway
// serves the other programs meanwhile; it holds the camera as a stream does. `since_ns`: when it was asked.
struct Waiting { call: wire::Call, owner: u64, camera: u8, key: Key, width: u16, height: u16, rate: u8, since_ns: u64 }
const WAITING: usize = 4; // opens waiting at once; one more is opened at once, the others held meanwhile

// A camera read waiting for its frame (158-DRV-0082): its answer deferred, its lent buffer minted into a slot of its own
// (`slot`, mapped as `out`), so receiving another request does not replace it.
// `due`: the frame's number and time, fixed when the read came, as a read that waits in the gateway has them.
struct Reading { call: wire::Call, owner: u64, slot: usize, out: Mapping, capacity: u32, due: (u32, u64) }
const READINGS: usize = 8; // reads waiting at once; one more waits in the gateway as before
const WAIT_MS: u64 = 2000; // a wait longer than this ends: the open finishes the stop and the settling itself

impl Stream {
    fn period(&self) -> u64 { 1_000_000_000 / self.rate as u64 }
    // The frame made last, when reader `r` has not had it.
    fn unseen(&self, r: usize) -> Option<idl::Frame> {
        let torn = matches!(&self.source, Source::Camera(live) if live.torn || live.gone);
        self.made.filter(|f| choices::at_once(Some(f.sequence), self.readers[r].seen, torn))
    }

    fn flight(&self) -> Option<With> { match &self.source { Source::Camera(live) => live.flight.map(|f| f.with), Source::Pattern(_) => None } }

    fn key(&self) -> Key { match &self.source { Source::Pattern(n) => Key::Pattern(*n), Source::Camera(live) => Key::Camera(live.camera) } }

    fn due(&self) -> (u32, u64) {
        let latest = ((mind::time::monotonic_ns() - self.start_ns) / self.period()) as u32 + 1;
        let sequence = (self.sequence + 1).max(latest);
        (sequence, self.start_ns + (sequence - 1) as u64 * self.period())
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(self.frame.as_mut_slice().as_mut_ptr() as *mut u32, self.width * self.height) }
    }
}

// The camera's packets into its frames; Ok(bytes taken), Err once the camera or usb_host is gone.
fn pump(host: &mut Host, live: &mut Live) -> mind::Result<usize> {
    let mut good = false;
    let now = mind::time::monotonic_ns();
    if live.pumped_ns != 0 { live.longest_gap_ns = live.longest_gap_ns.max(now - live.pumped_ns); }
    (live.pumps, live.pumped_ns) = (live.pumps + 1, now);
    let written = if live.bulk.is_some() && !live.streamed { pump_bulk(host, live, &mut good)? } else if let Some(bulk) = live.bulk.as_mut() {
        // The transfers usb_host took since the last pump, a page each at most, in order (158-DRV-0082).
        let Live { assembler, packets, bytes, damaged, header, header_len, .. } = live;
        host.isochronous(live.camera, live.endpoint, |data, failed| {
            *packets += 1; *bytes += data.len() as u64;
            if failed { *damaged += 1; bulk.failed(assembler); return; }
            if *header_len == 0 && data.len() >= 2 { *header_len = data.len().min(12); header[..*header_len].copy_from_slice(&data[..*header_len]); }
            if bulk.transfer(assembler, data, BULK_STREAM_BYTES) == Some(true) { good = true; }
        })?
    } else {
        host.isochronous(live.camera, live.endpoint, |packet, damaged| {
            live.packets += 1; live.bytes += packet.len() as u64;
            if damaged { live.damaged += 1; }
            if live.header_len == 0 && packet.len() >= 2 { live.header_len = packet.len().min(12); live.header[..live.header_len].copy_from_slice(&packet[..live.header_len]); }
            if packet.len() >= 2 { live.bits = (live.bits.0 | packet[1], live.bits.1 & packet[1]); }
            if live.assembler.feed(packet, damaged) == Some(true) { good = true; }
        })?
    };
    // A frame the camera marked in error (the payload header's ERR bit): its stream's error code asked, which says why.
    let marked = live.assembler.causes.error_bit;
    if marked > live.asked_at && live.codes.iter().sum::<u32>() < ERROR_ASKS && live.codes[9] == 0 {
        live.asked_at = marked;
        let got = host.control(live.camera, 0xA1, uvc::GET_CUR, (uvc::STREAM_ERROR as u16) << 8, live.interface, 1);
        live.codes[match got { Ok(n) if n >= 1 => (host.buffer()[0] as usize).min(8), _ => 9 }] += 1;
    }
    if good {
        if live.good_ns == 0 { mind::println!("[VIDEO] FIRST FRAME AFTER {} MS: {} PACKETS, {} BYTES", (mind::time::monotonic_ns() - live.opened_ns) / 1_000_000, live.packets, live.bytes); }
        live.good_ns = mind::time::monotonic_ns();
    }
    live.most_taken = live.most_taken.max(written);
    Ok(written)
}

// A bulk camera's transfers where usb_host keeps none queued (EHCI, 158-DRV-0072): until a frame ends, or for
// BULK_ROUND_NS. usb_host waits for each, and the camera streams from the commit on at its sensor's pace, so a transfer
// waits for its bytes to be made; a second camera beside it starves (158-DRV-0082). A transfer that times out or fails
// (usb_host resets the endpoint) drops its payload; Err only when the camera or usb_host is gone.
fn pump_bulk(host: &mut Host, live: &mut Live, good: &mut bool) -> mind::Result<usize> {
    let started = mind::time::monotonic_ns();
    let limit = BULK_MAX.min(host.buffer().len());
    let mut taken = 0;
    let Live { bulk: Some(bulk), assembler, camera, endpoint, packets, bytes, damaged, header, header_len, .. } = live else { return Ok(0) };
    loop {
        let asked = bulk.next(limit);
        match host.bulk(*camera, *endpoint, 0, asked) {
            Ok(got) => {
                *packets += 1; *bytes += got as u64; taken += got;
                let data = &host.buffer()[..got];
                if *header_len == 0 && got >= 2 { *header_len = got.min(12); header[..*header_len].copy_from_slice(&data[..*header_len]); }
                if bulk.transfer(assembler, data, asked) == Some(true) { *good = true; }
            }
            Err(mind::Error::Other(ERR_TIMEOUT)) | Err(mind::Error::Invalid) => { bulk.failed(assembler); *damaged += 1; break; }
            Err(e) => return Err(e),
        }
        if *good || mind::time::monotonic_ns() - started > BULK_ROUND_NS { break; }
    }
    Ok(taken)
}

// A stream's pumps and the longest time between two, for the log: usb_host's queue for it must outlast that. A Motion
// JPEG stream's decodes too (158-DRV-0084).
fn timing(live: &Live) -> String {
    let decodes = if !live.mjpeg {
        if live.dropped == 0 { String::new() } else { format!("; {} FRAMES DROPPED (THE FIRST: {})", live.dropped, live.why.to_uppercase()) }
    } else {
        let by = match live.trust { t if t == Default::default() => String::new(), t => format!(", {} BY THE VIDEO ENGINE{}{}", t.decoded, if t.failures == 0 { String::new() } else { format!(", WHICH FAILED AT {}", t.failures) },
            if t.refused.is_empty() { String::new() } else { format!(" (NOT ASKED {}: {})", if t.for_now() { "FOR NOW" } else { "ANY MORE" }, t.refused) }) };
        let here = if live.here == 0 { String::new() } else { format!(", {} IN THE GATEWAY'S LOOP", live.here) };
        format!("; MJPEG: {} DECODED IN {} MS EACH{}{}, THE LONGEST {} MS, {} DROPPED{}", live.decoded, live.decode_ns / live.decoded.max(1) as u64 / 1_000_000, by, here, live.longest_decode_ns / 1_000_000,
            live.dropped, if live.why.is_empty() { String::new() } else { format!(" (THE FIRST: {})", live.why.to_uppercase()) })
    };
    format!("[VIDEO]   {} PUMPS IN {} MS, THE LONGEST GAP {} MS{}{}", live.pumps, (mind::time::monotonic_ns() - live.opened_ns) / 1_000_000, live.longest_gap_ns / 1_000_000,
        if live.bulk.is_none() { "" } else if live.streamed { ", BULK KEPT POLLED BY USB_HOST" } else { ", BULK READ BY WAITING TRANSFERS" }, decodes)
}

// A stream's reads for the log: how many were answered and the longest time between two (158-DRV-0082).
fn answered(r: &Reader) -> String { format!(" ({} READS ANSWERED, AT MOST {} MS APART)", r.answers, r.apart_ns / 1_000_000) }

// What a closed stream's line says of its reads, and how many followers end with it (video.wit 1.3).
fn ended(s: &Stream) -> String {
    let left = s.readers.len() - 1;
    format!("{}{}", answered(&s.readers[0]), if left == 0 { String::new() } else { format!(", {} FOLLOWING IT TOLD", left) })
}

// Reader `r` of stream `s`, a follower, leaves it: said with what it was given.
fn leave(s: &mut Stream, r: usize, how: &str) {
    let gone = s.readers.remove(r);
    mind::println!("[VIDEO] PID {} {} FOLLOWING PID {}{}", gone.pid, how, s.owner, answered(&gone));
}

// What a camera stream got, for the log: why frames broke and how they ended, the packets, and the camera's error codes
// are said a line each, since a log record holds 200 bytes (158-DRV-0082); the frames' counts are given.
fn report(live: &Live) -> String {
    let c = live.assembler.causes;
    mind::println!("[VIDEO]   BROKEN BY: {} ERROR BIT, {} DAMAGED, {} BAD HEADER, {} OVERFLOW, {} BULK START, {} BULK FAILED, {} SIZE, {} EMPTY; ENDED BY EOF {}, BY FID {}",
        c.error_bit, c.damaged, c.header, c.overflow, c.bulk_start, c.bulk_failed, c.size, c.empty, c.by_eof, c.by_fid);
    mind::println!("[VIDEO]   {} PACKETS OF {} BYTES, {} DAMAGED, FIRST HEADER {:02X?}", live.packets, live.bytes, live.damaged, &live.header[..live.header_len]);
    if live.bits.0 != 0 { mind::println!("[VIDEO]   ITS HEADERS' BITS: {:02X} IN ANY, {:02X} IN ALL", live.bits.0, live.bits.1); }
    let asked: u32 = live.codes.iter().sum();
    if asked > 0 {
        let codes: Vec<String> = live.codes.iter().zip(ERROR_CODES).filter(|(n, _)| **n > 0).map(|(n, name)| format!("{} {}", n, name)).collect();
        mind::println!("[VIDEO]   ITS ERROR CODE, ASKED {} TIMES: {}", asked, codes.join(", "));
    }
    format!("{} GOOD FRAMES, {} BROKEN, THE LAST {} BYTES OF {}", live.assembler.good, live.assembler.broken, live.assembler.last_bytes,
        live.size.exact_bytes().unwrap_or(live.assembler.capacity()))
}

impl Usb {
    // Claims the control and streaming interfaces of every camera usb_host has and this gateway does not hold yet, at most
    // every LOOK_MS; the cameras are kept in their handles' order (the controller, then the device).
    fn look(&mut self) {
        let now = mind::time::uptime_ms();
        if self.looked != 0 && now.wrapping_sub(self.looked) < LOOK_MS { return; }
        self.looked = now.max(1);
        let Some(host) = self.host.as_mut() else { return };
        let mut claimed: Vec<(u32, Interface)> = Vec::new();
        // Invalid: a new usb_host instance, which the next claim attaches to; at once, so this look already drops the
        // cameras of the old one, where the first open after a restart failed (158-DRV-0082).
        let mut again = true;
        while claimed.len() < CLAIMED {
            match host.claim() { Ok(c) => claimed.push(c), Err(mind::Error::Invalid) if again => again = false, Err(_) => break }
        }
        // A camera claimed from an earlier usb_host instance is gone with it: its handle names nothing now, and the same
        // camera is claimed again below under the new one (the Ryzen's, 2026-11-22: `CAMERAS: 0 V, 1 V, 2 IR, 3 IR`).
        let now_attach = host.attaches();
        self.cameras.retain(|c| { let stale = c.attach != now_attach; if stale { mind::println!("[VIDEO] CAMERA \"{}\" GONE: USB_HOST STARTED AGAIN", c.name); } !stale });
        // Two interfaces of one device differ only in a handle's low byte.
        let pairs: Vec<(u32, u32, Interface)> = claimed.iter().filter(|(_, i)| i.subclass == uvc::SUBCLASS_CONTROL).filter_map(|&(control, info)| {
            claimed.iter().find(|(h, i)| i.subclass == uvc::SUBCLASS_STREAMING && h & !0xFF == control & !0xFF).map(|&(streaming, _)| (control, streaming, info))
        }).collect();
        for &(handle, _) in &claimed { if !pairs.iter().any(|&(c, s, _)| handle == c || handle == s) { let _ = host.release(handle); } }
        for (control, streaming, info) in pairs {
            if self.cameras.len() >= LISTED { let _ = host.release(control); let _ = host.release(streaming); continue; }
            // One that cannot be read stays claimed, so it is not looked at again until it is plugged in again.
            let Some(described) = describe(host, control, &info) else { continue };
            let offered = described.largest(WIDEST).map_or((0, 0, 0), |f| (f.width, f.height, f.max_rate().min(255) as u8));
            let name = product(host, control).unwrap_or_else(|| Text::new(&format!("USB CAMERA {:04X}:{:04X}", info.vendor, info.product)).unwrap_or_default());
            mind::println!("[VIDEO] CAMERA {:04X}:{:04X} \"{}\": UVC {:X}.{:02X}, INTERFACES {} AND {}, ENDPOINT {:02X} {}; OFFERED AT {}X{} UP TO {}/S",
                info.vendor, info.product, name, described.version >> 8, described.version & 0xFF, described.control, described.streaming, described.endpoint,
                if described.bulk { "BULK" } else { "ISOCHRONOUS" }, offered.0, offered.1, offered.2);
            log_formats(&described);
            let modes = camera_modes(&described, info.speed);
            log_modes(&modes);
            self.cameras.push(Camera { control, streaming, info: described, name, offered, modes, settle: Default::default(), halt_ms: 0, attach: host.attaches(), speed: info.speed });
            self.cameras.sort_by_key(|c| c.streaming);
            let order: Vec<String> = self.cameras.iter().enumerate().map(|(n, c)| format!("{} \"{}\"", n, c.name)).collect();
            mind::println!("[VIDEO] CAMERAS: {}", order.join(", "));
        }
    }

    fn camera(&self, streaming: u32) -> Option<&Camera> { self.cameras.iter().find(|c| c.streaming == streaming) }

    // The next stop step of camera `at` (158-DRV-0082): its bulk endpoint's halt cleared, as Linux stops a bulk camera, or
    // its one setting selected again, without which a camera kept its old frame size (158-DRV-0083). A failed step is
    // said and the next one tried; Err when usb_host is gone.
    fn step(&mut self, at: usize) -> Result<(), (mind::Error, u32)> {
        let Some(host) = self.host.as_mut() else { self.cameras.iter_mut().for_each(|c| c.settle.next = None); return Ok(()) };
        let c = &mut self.cameras[at];
        let Some(step) = c.settle.next else { return Ok(()) };
        let started = mind::time::monotonic_ns();
        let result = match step {
            choices::Step::Halt => host.control(c.streaming, 0x02, 1, 0, c.info.endpoint as u16, 0).map(drop),
            choices::Step::Reset => host.select(c.streaming, 0).map(drop),
        };
        let now = mind::time::monotonic_ns();
        let took = ((now - started) / 1_000_000) as u32;
        c.settle.done(step, now);
        match (step, result) {
            (_, Err(e)) if host_gone(e) => return Err((e, c.streaming)),
            (choices::Step::Halt, Err(e)) => mind::println!("[VIDEO] \"{}\": THE BULK ENDPOINT'S CLEAR-HALT FAILED ({:?})", c.name, e),
            (choices::Step::Reset, Err(e)) => mind::println!("[VIDEO] \"{}\": SETTING 0 OF THE BULK CAMERA FAILED ({:?})", c.name, e),
            (choices::Step::Halt, Ok(())) => c.halt_ms = took,
            (choices::Step::Reset, Ok(())) => mind::println!("[VIDEO] \"{}\": STOPPED {} MS AFTER ITS CLOSE: CLEAR-HALT {} MS, SETTING 0 {} MS, A STEP A TURN",
                c.name, (now - c.settle.closed_ns) / 1_000_000, c.halt_ms, took),
        }
        Ok(())
    }

    // One stop step of the first camera that has one; Ok(true) while steps remain.
    fn stop_step(&mut self) -> Result<bool, (mind::Error, u32)> {
        let Some(at) = self.cameras.iter().position(|c| c.settle.next.is_some()) else { return Ok(false) };
        self.step(at)?;
        Ok(self.cameras.iter().any(|c| c.settle.next.is_some()))
    }

    // A camera is gone (unplugged), or with None every one (usb_host restarted): they are looked for again. The one's
    // interfaces are given back, or one still there, whose request failed once, is never found again (205-DRV-0168).
    fn lost(&mut self, streaming: Option<u32>) {
        let Usb { host, cameras, looked, .. } = self;
        cameras.retain(|c| {
            let gone = streaming.is_none_or(|s| s == c.streaming);
            if gone { mind::println!("[VIDEO] CAMERA \"{}\" GONE", c.name); }
            if let (true, Some(_), Some(host)) = (gone, streaming, host.as_mut()) { let _ = host.release(c.streaming); let _ = host.release(c.control); }
            !gone
        });
        *looked = 0;
    }
}

// Whether an error from usb_host means it restarted (every handle gone) rather than this camera alone.
fn host_gone(e: mind::Error) -> bool { matches!(e, mind::Error::Peer) }

// The camera's descriptors, read through its control interface (the device's GET_DESCRIPTOR).
fn describe(host: &mut Host, control: u32, info: &Interface) -> Option<uvc::Camera> {
    let read = host.control(control, 0x80, 6, 0x0200, 0, 9).ok().and_then(|_| {
        let total = u16::from_le_bytes([host.buffer()[2], host.buffer()[3]]).clamp(9, CONTROL_MAX as u16);
        host.control(control, 0x80, 6, 0x0200, 0, total).ok()
    });
    let Some(got) = read else { mind::println!("[VIDEO] VIDEO CLASS DEVICE {:04X}:{:04X}: ITS DESCRIPTORS CANNOT BE READ", info.vendor, info.product); return None };
    log_descriptors(&host.buffer()[..got]);
    let camera = uvc::parse(&host.buffer()[..got]);
    if camera.is_none() { mind::println!("[VIDEO] VIDEO CLASS DEVICE {:04X}:{:04X}: NO CONTROL AND STREAMING INTERFACES WITH A FRAME SIZE IN {} BYTES OF DESCRIPTORS", info.vendor, info.product, got); }
    camera
}

// A camera's configuration descriptor in hex, DESCRIBED bytes a line and a little apart (a burst of lines is dropped):
// the host cases of its modes are made from them (158-DRV-0083).
fn log_descriptors(bytes: &[u8]) {
    let lines = bytes.len().div_ceil(DESCRIBED);
    for (n, chunk) in bytes.chunks(DESCRIBED).enumerate() {
        let mut line = String::with_capacity(2 * DESCRIBED);
        for b in chunk { line += &format!("{:02X}", b); }
        mind::println!("[VIDEO]   DESCRIPTORS {}/{}: {}", n + 1, lines, line);
        let _ = mind::time::sleep(2);
    }
}

// The device's product string (the first 24 characters, ASCII).
fn product(host: &mut Host, control: u32) -> Option<Text<24>> {
    host.control(control, 0x80, 6, 0x0100, 0, 18).ok()?;
    let index = host.buffer()[15];
    if index == 0 { return None; }
    let got = host.control(control, 0x80, 6, 0x0300 | index as u16, 0x0409, 255).ok()?;
    let mut name = String::new();
    for pair in host.buffer().get(2..got)?.chunks_exact(2).take(24) {
        let c = u16::from_le_bytes([pair[0], pair[1]]);
        name.push(if (0x20..0x7F).contains(&c) { c as u8 as char } else { '?' });
    }
    // Characters outside ASCII at its end (a camera's name in another script) are left out.
    Text::new(name.trim_end_matches(['?', ' ']))
}

// Every format's frame sizes and their rates (each listed interval's, 158-DRV-0083), and the streaming settings, a line
// each (log records are short).
fn log_formats(camera: &uvc::Camera) {
    for &(index, encoding) in &camera.formats {
        let mut line = format!("[VIDEO]   FORMAT {} {}:", index, match encoding { uvc::Encoding::Yuy2 => String::from("YUY2"), uvc::Encoding::Mjpeg => String::from("MJPEG"), uvc::Encoding::Other(f) => format!("{:02X?}", f) });
        for f in camera.frames.iter().filter(|f| f.format == index) {
            let rates: Vec<String> = f.listed().iter().map(|&i| format!("{}", 10_000_000u32.checked_div(i).unwrap_or(0))).collect();
            let size = format!(" {}X{} ({}/S)", f.width, f.height, rates.join(","));
            if line.len() + size.len() > 150 { mind::println!("{}", line); line = String::from("[VIDEO]    "); }
            line += &size;
        }
        mind::println!("{}", line);
    }
    let mut line = String::from("[VIDEO]   SETTINGS (BYTES A MICROFRAME):");
    for a in &camera.alternates { line += &format!(" {}={}", a.setting, a.bytes()); }
    mind::println!("{}", line);
}

// A camera's modes as `modes` lists them (video.wit 1.1, 158-DRV-0083): the descriptors' order, the first LISTED_MODES,
// each offered or not by choices::offered against what its streaming settings carry at the device's `speed`.
fn camera_modes(camera: &uvc::Camera, speed: u8) -> Vec<(uvc::Mode, idl::Mode)> {
    let capacity = camera.capacity(speed);
    camera.modes().into_iter().take(LISTED_MODES).map(|m| {
        let encoding = match m.encoding { uvc::Encoding::Yuy2 => idl::Encoding::Yuy2, uvc::Encoding::Mjpeg => idl::Encoding::Mjpeg, uvc::Encoding::Other(_) => idl::Encoding::Uncompressed };
        // YUY2's bytes are fixed by its size; a Motion JPEG frame's by its picture (158-DRV-0084).
        let (decoded, bytes) = match m.encoding { uvc::Encoding::Yuy2 => (true, m.bytes_per_second()), uvc::Encoding::Mjpeg => (true, 0), uvc::Encoding::Other(_) => (false, 0) };
        // A mode `open` cannot reach (MJPEG where YUY2 gives the same size and rate) is not offered: open streams the other.
        let offered = choices::offered(decoded, m.width, m.height, m.rate(), bytes, capacity) && camera.opens_as(&m);
        (m, idl::Mode { encoding, width: m.width, height: m.height, rate: m.rate().min(255) as u8, interval: m.interval, offered })
    }).collect()
}

// How many modes a camera has and offers, and why the others are not: a line for the log.
fn log_modes(modes: &[(uvc::Mode, idl::Mode)]) {
    let count = |f: &dyn Fn(&idl::Mode) -> bool| modes.iter().filter(|(_, m)| f(m)).count();
    let decoded = |m: &idl::Mode| matches!(m.encoding, idl::Encoding::Yuy2 | idl::Encoding::Mjpeg);
    mind::println!("[VIDEO]   MODES: {}, {} OFFERED ({} MJPEG); NOT: {} BEYOND {}X{} AT {}/S OR THE SETTINGS, {} OF ANOTHER ENCODING (NOT DECODED)", modes.len(),
        count(&|m| m.offered), count(&|m| m.offered && m.encoding == idl::Encoding::Mjpeg), count(&|m| decoded(m) && !m.offered),
        choices::WIDTHS.end(), choices::HEIGHTS.end(), choices::RATES.end(), count(&|m| m.encoding == idl::Encoding::Uncompressed));
}

// The modes a test pattern lists (video.wit 1.1): drawn by the gateway, each offered.
fn pattern_modes() -> Vec<idl::Mode> {
    choices::PATTERN_MODES.iter().map(|&(width, height, rate)| idl::Mode { encoding: idl::Encoding::Synthetic, width, height, rate, interval: 10_000_000 / rate as u32, offered: true }).collect()
}

// What `opened` says of a camera stream: the listed mode of the frame size it streams whose interval is nearest the
// committed one, and whether its frames are scaled to the size asked for.
fn camera_opened(number: u8, camera: &Camera, live: &Live, width: u16, height: u16) -> idl::Opened {
    let committed = (live.interval_ns / 100) as u32;
    let found = camera.modes.iter().enumerate().filter(|(_, (m, _))| m.format == live.size.format && m.frame == live.size.frame)
        .min_by_key(|(_, (m, _))| m.interval.abs_diff(committed));
    let (index, mode) = found.map_or((NO_MODE, idl::Mode::default()), |(i, (_, m))| (i as u16, *m));
    idl::Opened { camera: number, index, mode, scaled: (width, height) != (live.size.width, live.size.height) }
}

// What `opened` says of a pattern stream: its listed mode of that size and rate, or NO_MODE for another one it draws.
fn pattern_opened(number: u8, width: u16, height: u16, rate: u8) -> idl::Opened {
    let index = choices::PATTERN_MODES.iter().position(|&m| m == (width, height, rate)).map_or(NO_MODE, |i| i as u16);
    let mode = idl::Mode { encoding: idl::Encoding::Synthetic, width, height, rate, interval: 10_000_000 / rate.max(1) as u32, offered: true };
    idl::Opened { camera: number, index, mode, scaled: false }
}

// Probes and commits the frame size nearest `width` × `height` at `rate`, and selects the setting that carries it.
fn start(host: &mut Host, camera: &Camera, width: u16, height: u16, rate: u8) -> Result<Live, idl::Error> {
    let info = &camera.info;
    let Some(size) = info.choose(width, height, rate as u32).cloned() else { mind::println!("[VIDEO] \"{}\" HAS NO FORMAT THE GATEWAY DECODES (YUY2 OR MJPEG)", camera.name); return Err(idl::Error::Invalid) };
    let interval = size.interval(10_000_000 / rate as u32);
    let probe = uvc::Probe::new(info.version, size.format, size.frame, interval);
    let (number, length) = (info.streaming as u16, probe.length as u16);
    let failed = |what: &str, e: mind::Error| { mind::println!("[VIDEO] \"{}\": {} FAILED ({:?})", camera.name, what, e); idl::Error::NotFound };
    host.buffer_mut()[..probe.length].copy_from_slice(probe.as_bytes());
    let probed = mind::time::monotonic_ns();
    host.control(camera.streaming, 0x21, uvc::SET_CUR, (uvc::PROBE as u16) << 8, number, length).map_err(|e| failed("PROBE", e))?;
    let got = host.control(camera.streaming, 0xA1, uvc::GET_CUR, (uvc::PROBE as u16) << 8, number, length).map_err(|e| failed("PROBE'S ANSWER", e))?;
    let answer = uvc::Probe::from_bytes(&host.buffer()[..got]);
    host.control(camera.streaming, 0x21, uvc::SET_CUR, (uvc::COMMIT as u16) << 8, number, answer.length as u16).map_err(|e| failed("COMMIT", e))?;
    let probe_ms = ((mind::time::monotonic_ns() - probed) / 1_000_000) as u32;
    mind::println!("[VIDEO] \"{}\": ASKED FORMAT {} FRAME {} ({}X{}) INTERVAL {}; COMMITTED FORMAT {} FRAME {} INTERVAL {}, FRAMES UP TO {} BYTES, PAYLOADS UP TO {}",
        camera.name, size.format, size.frame, size.width, size.height, interval, answer.format(), answer.frame(), answer.interval(), answer.max_frame(), answer.max_payload());
    // The camera may have chosen another frame size of the format: its answer counts.
    let size = info.frames.iter().find(|f| f.format == answer.format() && f.frame == answer.frame() && matches!(f.encoding, uvc::Encoding::Yuy2 | uvc::Encoding::Mjpeg)).cloned().unwrap_or(size);
    let (bytes, exact) = size.buffer(answer.max_frame());
    let mjpeg = size.encoding == uvc::Encoding::Mjpeg;
    // A bulk camera has no setting to choose: it streams from the commit on, in payloads of up to its committed size,
    // and usb_host keeps its endpoint polled where it can (usb.wit 1.6), so other cameras' streams do not starve it.
    let streamed = info.bulk && match host.bulk_stream(camera.streaming, info.endpoint, true) {
        Ok(()) => true,
        Err(e) => { mind::println!("[VIDEO] \"{}\": NOT KEPT POLLED BY USB_HOST ({:?}): READ BY WAITING TRANSFERS, A CAMERA BESIDE IT MAY STARVE", camera.name, e); false }
    };
    let (endpoint, setting, bulk) = if info.bulk { (info.endpoint, 0, Some(uvc::Bulk::new(answer.max_payload()))) } else {
        let needed = if exact { bytes as u64 * 10_000_000 / answer.interval().max(1) as u64 } else { 0 };
        let Some(alternate) = info.setting(answer.max_payload(), needed, camera.speed) else { mind::println!("[VIDEO] \"{}\": NO ISOCHRONOUS SETTING", camera.name); return Err(idl::Error::Invalid) };
        host.select(camera.streaming, alternate.setting).map_err(|e| failed("SETTING", e))?;
        (alternate.endpoint, alternate.setting, None)
    };
    let now = mind::time::monotonic_ns();
    // Frame buffers that do not fit refuse the open, where an allocation's failure would end the gateway (158-DRV-0084).
    let Some(assembler) = uvc::Assembler::try_new(bytes, exact) else {
        mind::println!("[VIDEO] \"{}\": NO MEMORY FOR ITS FRAMES ({} BYTES, TWICE)", camera.name, if exact { bytes } else { bytes.min(uvc::GROWING) });
        if streamed { let _ = host.bulk_stream(camera.streaming, info.endpoint, false); }
        return Err(idl::Error::NoMemory);
    };
    Ok(Live { camera: camera.streaming, assembler, bulk, size, endpoint, setting, interval_ns: answer.interval().max(1) as u64 * 100,
        packets: 0, bytes: 0, damaged: 0, header: [0; 12], header_len: 0, bits: (0, 0xFF), given: 0, good_ns: 0, opened_ns: now, gone: false, streamed, pumps: 0, pumped_ns: 0, longest_gap_ns: 0, phases: [0; PHASES], most_taken: 0, copy: Vec::new(), flight: None, spare: None, probe_ms,
        mjpeg, trust: Default::default(), decoded: 0, here: 0, dropped: 0, decode_ns: 0, longest_decode_ns: 0, decoded_ns: 0, why: "", torn: false, interface: number, codes: [0; 10], asked_at: 0 })
}

// The camera's stream stopped, with what it got: an isochronous camera back to setting 0. A bulk one's stream in
// usb_host ends here; its clear-halt and its reset come after the closing program's answer, a step a turn of the loop
// (Usb::step, 158-DRV-0082). A camera gone is not asked.
fn stop(usb: &mut Usb, live: &Live) -> String {
    if let Some(host) = usb.host.as_mut().filter(|_| !live.gone) {
        if live.bulk.is_some() {
            if live.streamed { if let Err(e) = host.bulk_stream(live.camera, live.endpoint, false) { mind::println!("[VIDEO] THE BULK STREAM DID NOT STOP ({:?})", e); } }
            if let Some(c) = usb.cameras.iter_mut().find(|c| c.streaming == live.camera) { c.settle.closed(mind::time::monotonic_ns()); }
        } else if let Err(e) = host.select(live.camera, 0) { usb.lost(if host_gone(e) { None } else { Some(live.camera) }); }
    }
    mind::println!("{}", timing(live));
    mind::println!("{}", phases(live));
    report(live)
}

// The loop's longest turn in each phase while the stream was open, and the most one pump took (205-DRV-0157).
fn phases(live: &Live) -> String {
    let mut text = String::from("[VIDEO]   THE LOOP'S LONGEST:");
    for (k, name) in PHASE_NAMES.iter().enumerate() { text.push_str(&format!(" {} {} MS,", name, live.phases[k] / 1_000_000)); }
    text.push_str(&format!(" THE MOST ONE PUMP TOOK {} KIB OF {}", live.most_taken / 1024, USB_BUFFER / 1024));
    text
}

// A turn of `phase` that took `ns`, kept as each open camera stream's longest.
fn note(streams: &mut [Stream], phase: usize, ns: u64) {
    for s in streams.iter_mut() { if let Source::Camera(live) = &mut s.source { live.phases[phase] = live.phases[phase].max(ns); } }
}

// Every camera stream's packets are taken, but `except`'s and those whose camera went: between requests, so
// usb_host's queue does not fill, and while one reader waits for its frame, so the other cameras' streams go on
// (158-DRV-0082). True when a camera stream is open.
fn pump_all(streams: &mut [Stream], except: Option<usize>, usb: &mut Usb) -> bool {
    let (mut any, mut failed) = (false, None);
    for (i, s) in streams.iter_mut().enumerate() {
        let Source::Camera(live) = &mut s.source else { continue };
        any = true;
        if Some(i) == except || live.gone || choices::rests(usb.flights.len(), live.pumped_ns, mind::time::monotonic_ns()) { continue; }
        let Some(host) = usb.host.as_mut() else { continue };
        if let Err(e) = pump(host, live) { mind::println!("[VIDEO] PID {}'S CAMERA STOPPED ANSWERING ({:?}): {}", s.owner, e, report(live)); failed = Some((e, live.camera)); break; }
    }
    if let Some((e, handle)) = failed { lost(streams, usb, e, handle); }
    any
}

// Camera `handle`'s stop steps finished and its settling waited out before it is probed again, every other stream
// pumped meanwhile instead of held (158-DRV-0082). The time it waited.
fn settle(streams: &mut [Stream], usb: &mut Usb, handle: u32) -> u64 {
    let started = mind::time::monotonic_ns();
    loop {
        let Some(at) = usb.cameras.iter().position(|c| c.streaming == handle) else { break };
        let now = mind::time::monotonic_ns();
        if usb.cameras[at].settle.next.is_some() {
            if let Err((e, h)) = usb.step(at) { lost(streams, usb, e, h); break; }
        } else if usb.cameras[at].settle.ready(now) {
            break;
        } else if !pump_all(streams, None, usb) {
            // No stream to pump: the rest of the settling in one sleep.
            let left = (usb.cameras[at].settle.reset_ns + usb.cameras[at].settle.ms as u64 * 1_000_000).saturating_sub(now) / 1_000_000 + 1;
            let _ = mind::time::sleep(left as usize);
            continue;
        }
        let _ = mind::time::sleep(1);
    }
    mind::time::monotonic_ns() - started
}

// An open admitted, of `key` for `sender` at `width` × `height` and `rate`: its source started and its stream added, the
// camera mark lit. A camera still stopping or settling is waited for here, the other streams pumped (`settle`); `asked_ns`:
// when the open was asked, for the log of one that waited.
fn open_stream(streams: &mut Vec<Stream>, usb: &mut Usb, sender: u64, camera: u8, key: Key, (width, height, rate): (u16, u16, u8), asked_ns: u64) -> Result<(), idl::Error> {
    // The camera's place may have changed if one was lost while the earlier stream stopped.
    let source = match key {
        Key::Pattern(n) => Ok(Source::Pattern(n)),
        Key::Camera(handle) => {
            settle(streams, usb, handle);
            let waited = (mind::time::monotonic_ns() - asked_ns) / 1_000_000;
            let started = match (usb.host.as_mut(), usb.cameras.iter().find(|c| c.streaming == handle)) {
                (Some(host), Some(c)) => start(host, c, width, height, rate).map(Source::Camera),
                _ => Err(idl::Error::NotFound),
            };
            if let (Ok(Source::Camera(l)), Some(c)) = (&started, usb.cameras.iter_mut().find(|c| c.streaming == handle)) {
                let reset = c.settle.reset_ns;
                c.settle.opened(l.probe_ms);
                if reset != 0 {
                    mind::println!("[VIDEO] \"{}\": OPENED AGAIN {} MS AFTER ITS RESET, {} MS AFTER IT WAS ASKED (THE OTHER PROGRAMS SERVED MEANWHILE); ITS PROBE AND COMMIT {} MS; IT SETTLES {} MS NEXT",
                        c.name, (mind::time::monotonic_ns() - reset) / 1_000_000, waited, l.probe_ms, c.settle.ms);
                }
            }
            started
        }
    };
    let bytes = width as usize * height as usize * 4;
    // Where memory is short the other streams' second pages are given up: their frames are decoded in the loop if need be.
    let pages = Pages::new(bytes).or_else(|| { for s in streams.iter_mut() { if let Source::Camera(live) = &mut s.source { live.spare = None; } } Pages::new(bytes) });
    match (source, pages) {
        (Err(e), _) => Err(e),
        (Ok(Source::Camera(live)), None) => { let _ = stop(usb, &live); Err(idl::Error::NoMemory) }
        (Ok(_), None) => Err(idl::Error::NoMemory),
        (Ok(source), Some(frame)) => {
            let what = match &source {
                Source::Pattern(0) => String::from("test pattern"),
                Source::Pattern(_) => String::from("test pattern 2"),
                Source::Camera(l) => format!("CAMERA {} \"{}\" (ITS {}X{} {}, {})", camera, usb.camera(l.camera).map_or("", |c| c.name.as_str()), l.size.width, l.size.height,
                    if l.mjpeg { "MJPEG" } else { "YUY2" }, if l.bulk.is_some() { String::from("BULK") } else { format!("SETTING {}", l.setting) }),
            };
            let opened = match &source {
                Source::Pattern(_) => pattern_opened(camera, width, height, rate),
                Source::Camera(l) => usb.camera(l.camera).map_or_else(Default::default, |c| camera_opened(camera, c, l, width, height)),
            };
            mind::println!("[VIDEO] PID {} OPENED {} {}x{} AT {}/S{}; MODE {}", sender, what, width, height, rate, if streams.is_empty() { String::new() } else { format!(", BESIDE {} MORE", streams.len()) },
                if opened.index == NO_MODE { String::from("NONE LISTED") } else { format!("{}{}", opened.index, if opened.scaled { ", SCALED" } else { "" }) });
            streams.push(Stream { owner: sender, width: width as usize, height: height as usize, rate, start_ns: mind::time::monotonic_ns(), sequence: 0, frame, made: None, source, opened,
                readers: alloc::vec![Reader::new(sender)] });
            let _ = display::camera(DISPLAY);
            Ok(())
        }
    }
}

// A program's earlier place, before it opens or follows another stream: its own stream is stopped, its following ended.
fn depart(streams: &mut Vec<Stream>, usb: &mut Usb, mine: Option<(usize, usize)>) {
    match mine {
        None => {}
        Some((i, 0)) => { if let Source::Camera(live) = &streams.swap_remove(i).source { let _ = stop(usb, live); } }
        Some((i, r)) => leave(&mut streams[i], r, "STOPPED"),
    }
}

// A camera stream's packets could not be taken: its camera went, or with usb_host restarted every one. Their streams
// stay their owners' until closed, and take no more packets.
fn lost(streams: &mut [Stream], usb: &mut Usb, e: mind::Error, handle: u32) {
    let all = host_gone(e);
    usb.lost(if all { None } else { Some(handle) });
    for s in streams.iter_mut() { if let Source::Camera(live) = &mut s.source { if all || live.camera == handle { live.gone = true; } } }
}

// The next frame of pattern stream `at`: due at start + (n - 1) / rate; a reader that fell behind gets the latest due
// one. The cameras' streams are pumped while it is not due yet.
fn next_pattern(streams: &mut [Stream], at: usize, usb: &mut Usb) -> idl::Frame {
    let (sequence, due) = streams[at].due();
    // One reading of the clock a pass: a second one already past `due` wrapped the difference into a 60 s sleep.
    loop {
        let now = mind::time::monotonic_ns();
        if now >= due { break; }
        let left = ((due - now) / 1_000_000) as u32 + 1;
        let cameras = pump_all(streams, Some(at), usb);
        let _ = mind::time::sleep(if cameras { left.min(PUMP_MS) } else { left } as usize);
    }
    let s = &mut streams[at];
    let Source::Pattern(n) = s.source else { return idl::Frame::default() };
    let (width, height) = (s.width, s.height);
    video::fill(choices::pattern_frame(n, sequence, s.rate), width, height, s.pixels());
    s.sequence = sequence;
    let frame = idl::Frame { sequence, timestamp_us: due / 1000, width: width as u16, height: height as u16, bytes: 0 };
    s.made = Some(frame);
    frame
}

// A read of `sender`'s camera stream deferred with its buffer `pixels` (the slot the request brought it in, which the next
// request takes): a copy of the capability in a slot of its own, mapped. None when one step fails: the read is then
// answered as before. The request's own Call is dropped by the caller, which frees its slot.
fn defer_read(sender: u64, capacity: u32, pixels: usize, due: (u32, u64)) -> Option<Reading> {
    let slot = mind::ipc::mint(pixels, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0).ok()?;
    let Ok(out) = Mapping::new(slot) else { let _ = mind::ipc::drop_cap(slot); return None };
    let plain = mind::ipc::Received { data: [0; 2], sender, badge: 0, cap_received: false, is_call: true, irq: None, exit: None };
    let mut call = wire::Call::words(&plain, slot);
    if call.defer().is_err() { drop(out); let _ = mind::ipc::drop_cap(slot); return None; }
    Some(Reading { call, owner: sender, slot, out, capacity, due })
}

// A deferred read answered: then its mapping and its slot go.
fn finish_read(r: Reading, answer: Result<u32, idl::Error>) {
    let Reading { call, slot, out, .. } = r;
    let _ = idl::reply_read(call, answer);
    drop(out);
    let _ = mind::ipc::drop_cap(slot);
}

// Stream `s`'s picture of `frame` into reader `r`'s buffer `out` (at most `capacity` bytes); its number.
fn give(s: &mut Stream, r: usize, out: &mut Mapping, capacity: u32, mut frame: idl::Frame) -> u32 {
    let bytes = (capacity as usize).min(out.len()).min(s.width * s.height * 4);
    out.as_mut_slice()[..bytes].copy_from_slice(&s.frame.as_mut_slice()[..bytes]);
    frame.bytes = bytes as u32;
    let r = &mut s.readers[r];
    (r.last, r.seen) = (Some(frame), frame.sequence);
    let now = mind::time::monotonic_ns();
    if r.answers > 0 { r.apart_ns = r.apart_ns.max(now - r.answered_ns); }
    (r.answers, r.answered_ns) = (r.answers + 1, now);
    frame.sequence
}

// A read answered now into `pixels`: a frame another reader had made, the pattern's next frame, or the camera's (`ready`,
// when the poll already gave it; else waited for here).
fn read_into(streams: &mut [Stream], mine: Option<(usize, usize)>, usb: &mut Usb, capacity: u32, pixels: usize, ready: Option<Result<idl::Frame, idl::Error>>) -> Result<u32, idl::Error> {
    let Some((i, r)) = mine else { return Err(idl::Error::NotOpen) };
    let Ok(mut out) = Mapping::new(pixels) else { return Err(idl::Error::Invalid) };
    let next = match ready {
        Some(done) => done,
        None if streams[i].unseen(r).is_some() => streams[i].unseen(r).ok_or(idl::Error::NotOpen),
        None if matches!(streams[i].source, Source::Pattern(_)) => Ok(next_pattern(streams, i, usb)),
        None => next_camera(streams, i, usb),
    };
    next.map(|frame| give(&mut streams[i], r, &mut out, capacity, frame))
}

// The next frame of camera stream `at` into its pixels, waited for here: when it is due and a newer picture came, or
// half a camera frame later than the camera's next one was expected; the other cameras' streams are pumped meanwhile.
// Err(NotFound) without a frame shown for FIRST_MS, or when the camera is gone.
fn next_camera(streams: &mut [Stream], at: usize, usb: &mut Usb) -> Result<idl::Frame, idl::Error> {
    let due = streams[at].due();
    loop {
        let (done, taken) = poll_camera_at(streams, at, usb, due, false);
        if let Some(result) = done { return result; }
        pump_all(streams, Some(at), usb);
        if streams[at].source.gone() { return Err(idl::Error::NotFound); }
        if taken == 0 { let _ = mind::time::sleep(1); }
    }
}

// One look at camera stream `at` for the read of frame `sequence`, due at `due`: its packets taken, and the frame given
// into its pixels when it is due and a newer picture came, or half a camera frame later than the camera's next one was
// expected. A Motion JPEG frame that does not decode is dropped and the next one waited for (158-DRV-0084). None: not
// yet; Err(NotFound) without a frame shown for FIRST_MS, or when the camera is gone. Also the bytes taken. `later`: a picture
// given to the video engine is taken by the gateway's loop (`land`), None until then; else here, those before it first.
fn poll_camera_at(streams: &mut [Stream], at: usize, usb: &mut Usb, (sequence, due): (u32, u64), later: bool) -> (Option<Result<idl::Frame, idl::Error>>, usize) {
    let Source::Camera(live) = &streams[at].source else { return (Some(Err(idl::Error::NotOpen)), 0) };
    let handle = live.camera;
    let Some(name) = usb.camera(handle).map(|c| c.name).filter(|_| !live.gone) else { return (Some(Err(idl::Error::NotFound)), 0) };
    let camera = &name;
    let Some(host) = usb.host.as_mut() else { return (Some(Err(idl::Error::NotFound)), 0) };
    let Source::Camera(live) = &mut streams[at].source else { return (Some(Err(idl::Error::NotOpen)), 0) };
    let taken = match if choices::rests(usb.flights.len(), live.pumped_ns, mind::time::monotonic_ns()) { Ok(0) } else { pump(host, live) } {
        Ok(n) => n,
        Err(e) => {
            mind::println!("[VIDEO] \"{}\" STOPPED ANSWERING ({:?}): {}", camera, e, report(live));
            lost(streams, usb, e, handle);
            return (Some(Err(idl::Error::NotFound)), 0);
        }
    };
    let now = mind::time::monotonic_ns();
    let fresh = live.assembler.good > live.given;
    // The last picture again when no newer came, unless it holds a dropped frame's rows.
    let again = !live.torn && now >= due.max(live.good_ns) + live.interval_ns * 3 / 2;
    match live.flight.map(|f| f.with) {
        Some(With::Engine(_)) => return (if later { None } else { landed(streams, at, usb, sequence).map(Ok) }, taken),
        Some(With::Thread(number)) => return (finished(streams, at, usb, number).map(Ok), taken),
        None => {}
    }
    if now >= due && live.assembler.good > 0 && (fresh || again) {
        // A Motion JPEG frame shown before is in the pixels already.
        let shown = if !fresh && live.mjpeg && live.decoded > 0 { Ok(()) } else {
            match ahead(streams, at, usb, (sequence, due)) {
                Ahead::Begun | Ahead::Full if later => return (None, taken),
                Ahead::Begun => return (landed(streams, at, usb, sequence).map(Ok), taken),
                Ahead::Full => { land(streams, usb); return (None, taken); }
                Ahead::Beside => return (None, taken),
                Ahead::No => convert(streams, at, usb),
                Ahead::Bad(why) => Err(why),
            }
        };
        if let Some(frame) = made(streams, at, usb, (sequence, due), shown) { return (Some(Ok(frame)), taken); }
    }
    // Frames dropped one after another still end the wait FIRST_MS after the last one shown.
    let Source::Camera(live) = &mut streams[at].source else { return (Some(Err(idl::Error::NotOpen)), taken) };
    let shown = if live.mjpeg { live.decoded_ns } else { live.good_ns };
    if now - shown.max(live.opened_ns) > FIRST_MS * 1_000_000 {
        mind::println!("[VIDEO] \"{}\": NO GOOD FRAME FOR {} MS: {}", camera, FIRST_MS, report(live));
        mind::println!("{}", timing(live));
        (live.good_ns, live.decoded_ns) = (now, now); // the next read waits as long again
        return (Some(Err(idl::Error::NotFound)), taken);
    }
    (None, taken)
}

// What came of camera stream `at`'s frame for the read due at `due`: made in its pixels, or dropped.
fn made(streams: &mut [Stream], at: usize, usb: &Usb, (sequence, due): (u32, u64), shown: Result<(), &'static str>) -> Option<idl::Frame> {
    let s = &mut streams[at];
    let Source::Camera(live) = &mut s.source else { return None };
    match shown {
        Ok(()) => {
            let sequence = choices::number(sequence, s.sequence);
            let frame = idl::Frame { sequence, timestamp_us: due / 1000, width: s.width as u16, height: s.height as u16, bytes: 0 };
            (s.sequence, s.made) = (sequence, Some(frame));
            Some(frame)
        }
        Err(why) => {
            (live.dropped, live.torn) = (live.dropped + 1, true);
            if live.why.is_empty() { live.why = why; mind::println!("[VIDEO] \"{}\": A FRAME DROPPED: {}", usb.camera(live.camera).map_or("", |c| c.name.as_str()), why.to_uppercase()); }
            None
        }
    }
}

// A Motion JPEG frame decoded, which took the gateway `took`.
fn decoded(live: &mut Live, took: u64) {
    (live.decoded, live.decode_ns, live.longest_decode_ns, live.decoded_ns, live.torn) = (live.decoded + 1, live.decode_ns + took, live.longest_decode_ns.max(took), mind::time::monotonic_ns(), false);
}

// The last good frame copied, as a pump meanwhile may end the next one. Err: no memory for it, or a Motion JPEG frame of another size.
fn copied(live: &mut Live) -> Result<(usize, usize), &'static str> {
    live.given = live.assembler.good;
    live.copy.clear();
    if live.copy.try_reserve(live.assembler.ready().len()).is_err() { return Err("no memory for the frame's copy"); }
    live.copy.extend_from_slice(live.assembler.ready());
    let size = (live.size.width as usize, live.size.height as usize);
    if live.mjpeg && jpegdec::size(&live.copy) != Some(size) { return Err("a frame of another size, or no frame header"); }
    Ok(size)
}

// What became of a frame offered to the video engine: it is with it; it waits for room there; it is with a thread of the
// gateway's or waits for one; the gateway's loop makes it a picture; it is none.
enum Ahead { Begun, Full, Beside, No, Bad(&'static str) }

// Camera stream `at`'s last good frame, for the read due at `due`, given to the video engine beside the one it holds, so
// that it works on this one while that one is made pixels and given (205-DRV-0202); what the engine does not take, a thread.
fn ahead(streams: &mut [Stream], at: usize, usb: &mut Usb, due: (u32, u64)) -> Ahead {
    // A stream closed meanwhile leaves its picture to the engine's service, which drops it at the next start.
    usb.flights.retain(|&n| streams.iter().any(|s| s.flight() == Some(With::Engine(n))));
    let Source::Camera(live) = &mut streams[at].source else { return Ahead::No };
    if !live.mjpeg { return Ahead::No; }
    if let Some(engine) = usb.engine.as_mut().filter(|_| live.trust.asks(mind::time::monotonic_ns())) {
        let first = usb.flights.first().copied();
        if usb.flights.len() == FLIGHTS || first.is_some() && usb.full { return Ahead::Full; }
        let (began, given) = (mind::time::monotonic_ns(), live.given);
        let size = match copied(live) { Ok(size) => size, Err(why) => return Ahead::Bad(why) };
        match engine.start(&live.copy, size, first.unwrap_or(0), &mut live.trust) {
            engine::Started::Yes(number) => {
                live.flight = Some(Flight { with: With::Engine(number), due, spent_ns: mind::time::monotonic_ns() - began });
                usb.flights.push(number);
                return Ahead::Begun;
            }
            engine::Started::NoRoom if first.is_some() => { (live.given, usb.full) = (given, true); return Ahead::Full; }
            _ => {}
        }
    } else {
        if usb.beside.full() { return Ahead::Beside; }
        if let Err(why) = copied(live) { return Ahead::Bad(why); }
    }
    if hand(&mut streams[at], usb, due) { Ahead::Beside } else { Ahead::No }
}

// The frame copied for camera stream `s`, for the read due at `due`, given to a thread; false where there is none for it
// or no memory for its pages.
fn hand(s: &mut Stream, usb: &mut Usb, due: (u32, u64)) -> bool {
    let (width, height) = (s.width, s.height);
    let Source::Camera(live) = &mut s.source else { return false };
    let Some(pixels) = live.spare.take().or_else(|| Pages::new(width * height * 4)) else { return false };
    let size = (live.size.width as usize, live.size.height as usize);
    match usb.beside.give(beside::Job { copy: core::mem::take(&mut live.copy), size, pixels, width, height, made: Ok(()), took_ns: 0 }) {
        Ok(number) => { live.flight = Some(Flight { with: With::Thread(number), due, spent_ns: 0 }); true }
        Err(job) => { (live.copy, live.spare) = (job.copy, Some(job.pixels)); false }
    }
}

// Camera stream `at`'s picture that a thread makes as job `number`, once it is done: in the stream's pixels, or dropped.
fn finished(streams: &mut [Stream], at: usize, usb: &mut Usb, number: u32) -> Option<idl::Frame> {
    let mut job = usb.beside.take(number)?;
    let Stream { frame, source: Source::Camera(live), .. } = &mut streams[at] else { return None };
    let flight = live.flight.take()?;
    if job.made.is_ok() { core::mem::swap(frame, &mut job.pixels); decoded(live, job.took_ns); }
    (live.copy, live.spare) = (job.copy, Some(job.pixels));
    made(streams, at, usb, flight.due, job.made)
}

// The picture given to the video engine first, waited for and taken into its stream's pixels; a thread's, or decoded here,
// if the engine failed at it. That stream.
fn land(streams: &mut [Stream], usb: &mut Usb) -> Option<usize> {
    if usb.flights.is_empty() { return None; }
    let number = usb.flights.remove(0);
    usb.full = false;
    let at = streams.iter().position(|s| s.flight() == Some(With::Engine(number)))?;
    pump_all(streams, None, usb);
    let began = mind::time::monotonic_ns();
    let Stream { frame, width, height, source: Source::Camera(live), .. } = &mut streams[at] else { return None };
    let flight = live.flight.take()?;
    let shown = if usb.engine.as_mut().is_some_and(|e| e.take(number, frame, *width, *height, &mut live.trust)) {
        decoded(live, flight.spent_ns + mind::time::monotonic_ns() - began);
        Ok(())
    } else if hand(&mut streams[at], usb, flight.due) { return Some(at); } else { decode(streams, at, usb) };
    made(streams, at, usb, flight.due, shown);
    Some(at)
}

// Camera stream `at`'s picture at the video engine waited for here, those before it first: its frame `sequence`, unless it was dropped.
fn landed(streams: &mut [Stream], at: usize, usb: &mut Usb, sequence: u32) -> Option<idl::Frame> {
    while matches!(streams[at].flight(), Some(With::Engine(_))) && !usb.flights.is_empty() { land(streams, usb); }
    streams[at].made.filter(|f| f.sequence >= sequence && !matches!(&streams[at].source, Source::Camera(live) if live.torn))
}

// Camera stream `at`'s last good frame into its pixels here, in bands of BAND_ROWS rows with every camera's stream pumped
// between two, so a large frame does not outlast usb_host's queue for them (158-DRV-0083): YUY2 converted, Motion JPEG
// decoded where no thread could be had (158-DRV-0084). Err: why a Motion JPEG frame was not shown.
fn convert(streams: &mut [Stream], at: usize, usb: &mut Usb) -> Result<(), &'static str> {
    let Source::Camera(live) = &mut streams[at].source else { return Ok(()) };
    copied(live)?;
    decode(streams, at, usb)
}

// The copied frame into the pixels, as `convert` says.
fn decode(streams: &mut [Stream], at: usize, usb: &mut Usb) -> Result<(), &'static str> {
    let (width, height) = (streams[at].width, streams[at].height);
    let Source::Camera(live) = &mut streams[at].source else { return Ok(()) };
    let (size, mjpeg, copy) = ((live.size.width as usize, live.size.height as usize), live.mjpeg, core::mem::take(&mut live.copy));
    let pixels = streams[at].frame.as_mut_slice().as_mut_ptr() as *mut u32;
    let result = if !mjpeg {
        for band in (0..height).step_by(BAND_ROWS) {
            let out = unsafe { core::slice::from_raw_parts_mut(pixels, width * height) };
            video::yuy2_scaled_rows(&copy, size.0, size.1, out, width, height, band..(band + BAND_ROWS).min(height));
            pump_all(streams, None, usb);
        }
        Ok(())
    } else {
        let started = mind::time::monotonic_ns();
        let out = unsafe { core::slice::from_raw_parts_mut(pixels, width * height) };
        let done = jpeg(&copy, size, out, (width, height), &mut || { pump_all(streams, None, usb); });
        let took = mind::time::monotonic_ns() - started;
        if let (Ok(_), Source::Camera(live)) = (&done, &mut streams[at].source) { live.here += 1; decoded(live, took); }
        done
    };
    if let Source::Camera(live) = &mut streams[at].source { live.copy = copy; }
    result
}

// A Motion JPEG frame of `size` decoded into `out`, a picture of `width` × `height`; `between` every BAND_ROWS rows.
fn jpeg(frame: &[u8], size: (usize, usize), out: &mut [u32], (width, height): (usize, usize), between: &mut dyn FnMut()) -> Result<(), &'static str> {
    let mut rows = 0usize;
    jpegdec::decode(frame, size.0.max(size.1), &mut |y, row| {
        video::scale_row(y, row, size.1, out, width, height);
        rows += 1;
        if rows % BAND_ROWS == 0 { between(); }
    }).map(drop)
}

// A thread's job: its frame decoded into its pages.
fn make(job: &mut beside::Job) {
    let started = mind::time::monotonic_ns();
    let out = unsafe { core::slice::from_raw_parts_mut(job.pixels.as_mut_slice().as_mut_ptr() as *mut u32, job.width * job.height) };
    job.made = jpeg(&job.copy, job.size, out, (job.width, job.height), &mut || {});
    job.took_ns = mind::time::monotonic_ns() - started;
}

// Reads that waited for their frame, answered once it is there, the camera gone, or FIRST_MS without one. `look`: each one's
// camera is looked at too; else only the frames made are given.
fn answer(streams: &mut [Stream], usb: &mut Usb, readings: &mut Vec<Reading>, look: bool) {
    let mut j = 0;
    while j < readings.len() {
        let at = seat(streams, readings[j].owner);
        let done = match at {
            None => Some(Err(idl::Error::NotOpen)),
            Some((i, r)) if streams[i].unseen(r).is_some() => streams[i].unseen(r).map(Ok),
            Some((i, _)) if look => poll_camera_at(streams, i, usb, readings[j].due, true).0,
            Some(_) => None,
        };
        match done {
            None => j += 1,
            Some(result) => {
                let mut r = readings.swap_remove(j);
                let answer = result.map(|frame| at.map_or(0, |(i, seat)| give(&mut streams[i], seat, &mut r.out, r.capacity, frame)));
                finish_read(r, answer);
            }
        }
    }
}

// How many test patterns `video/synthetic` on the boot disk asks for: one, or two when its text begins with "2".
fn synthetic() -> usize {
    let first = mind::fs::File::open("video/synthetic").ok().map(|mut file| {
        let mut first = [0u8; 1];
        matches!(file.read(&mut first), Ok(1)).then_some(first[0])
    });
    choices::patterns(first)
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let patterns = synthetic();
    let host = if mind::dev::cap_info(mind::usb::SLOT_VIDEO).0 == CAP_KIND_ENDPOINT { Host::with_buffer(USB, USB_BUFFER).ok() } else { None };
    let engine = if mind::dev::cap_info(mind::nodes::SLOT_PICTURE).0 == CAP_KIND_ENDPOINT { Some(engine::Engine::new(PICTURE)) } else { None };
    // A CPU is left for the loop where there is more than one: its packets do not wait for a picture.
    let beside = beside::Threads::new((info.cpu_count.max(2) - 1).min(LISTED), make);
    let mut usb = Usb { host, cameras: Vec::new(), looked: 0, engine, flights: Vec::new(), full: false, beside };
    usb.look();
    if patterns > 0 { mind::println!("[VIDEO] SYNTHETIC SOURCE: video/synthetic on the boot disk{}", if patterns > 1 { ", TWO PATTERNS" } else { "" }); }
    if usb.cameras.is_empty() && patterns == 0 { mind::println!("[VIDEO] NO CAMERA{}", if usb.host.is_none() { " (NO USB)" } else { " ON USB NOW" }); }
    // A stream for each camera that has an owner (158-DRV-0082): two programs show two cameras at once.
    let mut streams: Vec<Stream> = Vec::new();
    let mut waiting: Vec<Waiting> = Vec::new();
    let mut readings: Vec<Reading> = Vec::new();
    let (mut marked, mut last) = (0usize, 0u64); // `last`: when the engine's last picture was taken, or last held none
    loop {
        // The mark is lit while a stream is open; a stream whose owner ended is closed.
        while let Some(j) = readings.iter().position(|r| !mind::process::alive(r.owner)) { finish_read(readings.swap_remove(j), Err(idl::Error::NotOpen)); }
        while let Some(i) = streams.iter().position(|s| !mind::process::alive(s.owner)) {
            let s = streams.swap_remove(i);
            let got = if let Source::Camera(live) = &s.source { stop(&mut usb, live) } else { String::new() };
            mind::println!("[VIDEO] PID {} ENDED: STREAM CLOSED AFTER {} FRAMES{} {}", s.owner, s.sequence, ended(&s), got);
        }
        for s in streams.iter_mut() { while let Some(r) = s.readers.iter().skip(1).position(|r| !mind::process::alive(r.pid)) { leave(s, r + 1, "ENDED"); } }
        if !streams.is_empty() && mind::time::uptime_ms().wrapping_sub(marked) >= MARK_MS {
            let at = mind::time::monotonic_ns();
            let _ = display::camera(DISPLAY);
            note(&mut streams, MARK, mind::time::monotonic_ns() - at);
            marked = mind::time::uptime_ms();
        }
        // A closed bulk camera's next stop step, after its program's answer (158-DRV-0082).
        let stopping = match usb.stop_step() { Ok(more) => more, Err((e, handle)) => { lost(&mut streams, &mut usb, e, handle); false } };
        // The opens whose camera is ready now (or gone, or waited for too long), answered (158-DRV-0082).
        let now = mind::time::monotonic_ns();
        while let Some(i) = waiting.iter().position(|w| {
            let ready = match w.key { Key::Camera(h) => usb.camera(h).is_none_or(|c| c.settle.ready(now)), Key::Pattern(_) => true };
            ready || !mind::process::alive(w.owner) || now - w.since_ns > WAIT_MS * 1_000_000
        }) {
            let w = waiting.swap_remove(i);
            let result = if mind::process::alive(w.owner) { open_stream(&mut streams, &mut usb, w.owner, w.camera, w.key, (w.width, w.height, w.rate), w.since_ns) } else { Err(idl::Error::NotFound) };
            if result.is_ok() { marked = mind::time::uptime_ms(); }
            let _ = idl::reply_open(w.call, result);
        }
        usb.beside.sweep(|number| streams.iter().any(|s| s.flight() == Some(With::Thread(number))));
        let at = mind::time::monotonic_ns();
        if usb.flights.is_empty() { last = at; }
        let live = pump_all(&mut streams, None, &mut usb);
        note(&mut streams, PUMPS, mind::time::monotonic_ns() - at);
        let at = mind::time::monotonic_ns();
        answer(&mut streams, &mut usb, &mut readings, true);
        // The engine's first picture, its readers answered at once: it works on the second meanwhile.
        if choices::land_first(usb.flights.len(), streams.iter().map(|s| s.readers.len()).sum(), readings.len(), mind::time::monotonic_ns() - last) {
            if land(&mut streams, &mut usb).is_some() { answer(&mut streams, &mut usb, &mut readings, false); }
            last = mind::time::monotonic_ns();
        }
        note(&mut streams, READS, mind::time::monotonic_ns() - at);
        let wait = if stopping || !waiting.is_empty() || !readings.is_empty() || !usb.flights.is_empty() { 1 } else if live { PUMP_MS } else if !streams.is_empty() { MARK_MS as u32 } else { 0 };
        let at = mind::time::monotonic_ns();
        let received = Endpoint::SERVICE.recv_timeout(RECEIVED_CAP, wait);
        note(&mut streams, WAIT, mind::time::monotonic_ns() - at);
        let request = match received {
            Ok(request) => request,
            // No request came: the next turn takes the engine's picture.
            Err(_) => { last = 0; continue; }
        };
        let handled = mind::time::monotonic_ns();
        let sender = request.sender;
        let (request, mut call) = match idl::decode(&request, RECEIVED_CAP) { Ok(decoded) => decoded, Err(reason) => { if request.is_call { let _ = wire::reject(reason); } continue; } };
        let mine = seat(&streams, sender);
        let _ = match request {
            idl::Request::Cameras => {
                usb.look();
                let mut list: [idl::Camera; LISTED] = Default::default();
                let mut count = 0;
                for c in usb.cameras.iter().take(choices::real(usb.cameras.len(), patterns, LISTED)) { list[count] = idl::Camera { name: c.name, width: c.offered.0, height: c.offered.1, rate: c.offered.2, synthetic: false }; count += 1; }
                for n in 0..patterns {
                    let name = if n == 0 { "test pattern" } else { "test pattern 2" };
                    list[count] = idl::Camera { name: Text::new(name).unwrap_or_default(), width: video::MAX_WIDTH as u16, height: video::MAX_HEIGHT as u16, rate: video::MAX_RATE, synthetic: true }; count += 1;
                }
                idl::reply_cameras(call, &list[..count])
            }
            idl::Request::Open { camera, width, height, rate } => {
                usb.look();
                // The cameras in the order `cameras` lists them: the USB ones, then the patterns. Busy while another
                // task owns this camera (video.wit), or waits for it (158-DRV-0082); another camera may stream beside it.
                let handles: Vec<u32> = usb.cameras.iter().map(|c| c.streaming).collect();
                let key = choices::key(camera, &handles, patterns, LISTED);
                let mut held: Vec<(u64, Key)> = streams.iter().filter(|s| !s.source.gone()).map(|s| (s.owner, s.key())).collect();
                held.extend(waiting.iter().map(|w| (w.owner, w.key)));
                let admitted = choices::admit(&held, sender, key).map_err(|refused| match refused { choices::Refused::NotFound => idl::Error::NotFound, choices::Refused::Busy => idl::Error::Busy });
                let checked = if let Err(e) = admitted { Err(e) }
                    else if matches!(key, Some(Key::Pattern(_))) && !video::supported(width as usize, height as usize, rate) { Err(idl::Error::Invalid) }
                    else if matches!(key, Some(Key::Camera(_))) && !choices::opens(width, height, rate as u32) { Err(idl::Error::Invalid) }
                    else { Ok(()) };
                match (checked, key) {
                    (Err(e), _) => idl::reply_open(call, Err(e)),
                    (Ok(()), None) => idl::reply_open(call, Err(idl::Error::NotFound)),
                    (Ok(()), Some(key)) => {
                        // An earlier stream of the same owner is closed first (`held` and `streams` differ by the gone ones).
                        depart(&mut streams, &mut usb, mine);
                        // A camera still stopping or settling: the open waits for it, its answer deferred, and the other
                        // programs are served meanwhile, so their pictures go on (158-DRV-0082).
                        let now = mind::time::monotonic_ns();
                        let settling = match key { Key::Camera(h) => usb.camera(h).is_some_and(|c| !c.settle.ready(now)), Key::Pattern(_) => false };
                        if settling && waiting.len() < WAITING && call.defer().is_ok() {
                            mind::println!("[VIDEO] PID {} WAITS FOR CAMERA {} TO SETTLE; THE OTHER PROGRAMS ARE SERVED MEANWHILE", sender, camera);
                            waiting.push(Waiting { call, owner: sender, camera, key, width, height, rate, since_ns: now });
                            Ok(())
                        } else {
                            let result = open_stream(&mut streams, &mut usb, sender, camera, key, (width, height, rate), now);
                            if result.is_ok() { marked = mind::time::uptime_ms(); }
                            idl::reply_open(call, result)
                        }
                    }
                }
            }
            idl::Request::Read { capacity, pixels } => {
                // A frame another reader of the stream had made is given at once, by `read_into` (video.wit 1.3).
                let camera_stream = mine.filter(|&(i, r)| matches!(streams[i].source, Source::Camera(_)) && streams[i].unseen(r).is_none());
                // A camera read whose frame is not there yet waits with its answer deferred, its buffer in a slot of its
                // own, so the gateway serves the other programs meanwhile (158-DRV-0082); else it is answered now.
                let due = camera_stream.map(|(i, _)| streams[i].due());
                let now_or_later = camera_stream.zip(due).map(|((i, _), due)| poll_camera_at(&mut streams, i, &mut usb, due, true).0);
                match (due, now_or_later) {
                    (Some(due), Some(None)) if readings.len() < READINGS => match defer_read(sender, capacity, pixels, due) {
                        Some(reading) => { drop(call); readings.push(reading); Ok(()) }
                        None => {
                            let result = read_into(&mut streams, mine, &mut usb, capacity, pixels, None);
                            idl::reply_read(call, result)
                        }
                    },
                    (_, now) => {
                        let result = read_into(&mut streams, mine, &mut usb, capacity, pixels, now.flatten());
                        idl::reply_read(call, result)
                    }
                }
            }
            idl::Request::Frame => {
                let last = mine.ok_or(idl::Error::NotOpen).and_then(|(i, r)| streams[i].readers[r].last.ok_or(idl::Error::NotOpen));
                idl::reply_frame(call, last.as_ref().map_err(|e| *e))
            }
            idl::Request::Modes { camera } => {
                usb.look();
                let handles: Vec<u32> = usb.cameras.iter().map(|c| c.streaming).collect();
                let listed: Result<Vec<idl::Mode>, idl::Error> = match choices::key(camera, &handles, patterns, LISTED) {
                    Some(Key::Pattern(_)) => Ok(pattern_modes()),
                    Some(Key::Camera(handle)) => usb.camera(handle).map(|c| c.modes.iter().map(|(_, m)| *m).collect()).ok_or(idl::Error::NotFound),
                    None => Err(idl::Error::NotFound),
                };
                idl::reply_modes(call, listed.as_deref().map_err(|e| *e))
            }
            idl::Request::Opened => {
                let opened = mine.map(|(i, _)| streams[i].opened).ok_or(idl::Error::NotOpen);
                idl::reply_opened(call, opened.as_ref().map_err(|e| *e))
            }
            idl::Request::Close => {
                let result = if let Some((i, r)) = mine.filter(|&(_, r)| r > 0) {
                    leave(&mut streams[i], r, "STOPPED");
                    Ok(())
                } else if let Some((i, _)) = mine {
                    let s = streams.swap_remove(i);
                    let got = if let Source::Camera(live) = &s.source { stop(&mut usb, live) } else { String::new() };
                    mind::println!("[VIDEO] PID {} CLOSED AFTER {} FRAMES{} {}", sender, s.sequence, ended(&s), got);
                    Ok(())
                } else { Err(idl::Error::NotOpen) };
                idl::reply_close(call, result)
            }
            idl::Request::Follow { camera } => {
                usb.look();
                let handles: Vec<u32> = usb.cameras.iter().map(|c| c.streaming).collect();
                let key = choices::key(camera, &handles, patterns, LISTED);
                let held: Vec<(Key, Vec<u64>)> = streams.iter().filter(|s| !s.source.gone()).map(|s| (s.key(), s.readers.iter().map(|r| r.pid).collect())).collect();
                let result = match choices::follow(&held, sender, key) {
                    Err(choices::Unfollowed::NotFound) => Err(idl::Error::NotFound),
                    Err(choices::Unfollowed::NotOpen) => Err(idl::Error::NotOpen),
                    Err(choices::Unfollowed::Own) => Err(idl::Error::Invalid),
                    Err(choices::Unfollowed::Full) => Err(idl::Error::Busy),
                    Ok(()) => {
                        depart(&mut streams, &mut usb, mine);
                        match streams.iter_mut().find(|s| !s.source.gone() && Some(s.key()) == key) {
                            None => Err(idl::Error::NotOpen), // its camera went as the caller's earlier stream stopped
                            Some(s) => {
                                s.readers.push(Reader::new(sender));
                                mind::println!("[VIDEO] PID {} FOLLOWS CAMERA {} OF PID {}: {}X{} AT {}/S, {} FOLLOWING", sender, camera, s.owner, s.width, s.height, s.rate, s.readers.len() - 1);
                                Ok(idl::Followed { width: s.width as u16, height: s.height as u16, rate: s.rate, opened: s.opened })
                            }
                        }
                    }
                };
                idl::reply_follow(call, result.as_ref().map_err(|e| *e))
            }
        };
        note(&mut streams, REQUEST, mind::time::monotonic_ns() - handled);
    }
}
