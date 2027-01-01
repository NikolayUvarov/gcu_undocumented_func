#![no_std]
#![no_main]
//! Test-only console program (QEMU `svckill` suite, 500-ASR-0020): a client that never stops asking one service, while the
//! suite stops that service, or the driver under it, again and again. When a call fails it starts over: it opens anew
//! every 200 ms, and ends if that takes more than two minutes. It ends too at the first byte that is not its own, and when a
//! call has no answer in half a minute. Its last line says what came and how often it had to start over.
//! Never packaged into the normal OS.
//! Usage: streams net A.B.C.D:PORT | sound | camera
use mind::abi::*;
use mind::idl::{socket, video};
use mind::ipc::Endpoint;
use mind::mem::Pages;

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_CAMERA, more: more::MICROPHONE);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const CAMERA: Endpoint = Endpoint(SLOT_CAMERA);
/// The bytes of one connection, and how long a client waits for its service: to come back, and to answer.
const PIECE: u64 = 1 << 20;
const BACK_MS: u64 = 120_000;
const ANSWER_MS: u64 = 30_000;

fn now() -> u64 { mind::time::monotonic_ns() / 1_000_000 }
fn end(code: u32, why: core::fmt::Arguments) -> ! { mind::println!("STREAMS: {}", why); mind::process::exit_with(code) }

/// What one client counts: units whole (connections, seconds of sound, frames), and the times it started over.
struct Tally { what: &'static str, units: u64, anew: u32, longest_ms: u64, said: u64 }

/// What the stack last said to a connection it did not make.
static REFUSED: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

impl Tally {
    fn new(what: &'static str) -> Self { Self { what, units: 0, anew: 0, longest_ms: 0, said: now() } }
    /// A line every two seconds: the suite reads the last.
    fn tick(&mut self) {
        if now() - self.said < 2_000 { return; }
        self.said = now();
        mind::println!("STREAMS {}: {} WHOLE, STARTED OVER {} TIMES, AT MOST {} MS UNTIL IT WENT ON", self.what, self.units, self.anew, self.longest_ms);
    }
    /// The service failed at `since`: `open` until it answers.
    fn again<T>(&mut self, since: u64, mut open: impl FnMut() -> Option<T>) -> T {
        self.anew += 1;
        loop {
            if let Some(opened) = open() { self.longest_ms = self.longest_ms.max(now() - since); return opened; }
            if now() - since > BACK_MS { end(3, format_args!("{}: NOT BACK IN {} S (THE STACK'S LAST REFUSAL OF A CONNECTION: {})", self.what, BACK_MS / 1000, REFUSED.load(core::sync::atomic::Ordering::Relaxed))); }
            let _ = mind::time::sleep(200);
            self.tick();
        }
    }
}

fn byte(connection: u32, at: u64) -> u8 { ((at * 31 + connection as u64 * 7) % 251) as u8 }

/// One connection: the odd ones send PIECE bytes the host checks, the even ones receive as many. Some(true): whole.
/// None: it broke, or none was made.
fn connection(address: u32, port: u16, n: u32) -> Option<bool> {
    let mut buffer = [0u8; 4096];
    let handle = match socket::tcp_connect(STACK, address, port, 5_000) {
        Ok(Ok(handle)) => handle,
        other => { REFUSED.store(match other { Ok(Err(error)) => error as u8, _ => 255 }, core::sync::atomic::Ordering::Relaxed); return None }
    };
    let broken = || { let _ = socket::close(STACK, handle); None::<bool> };
    // What the host is to do: the direction and the connection's number.
    let head = [if n % 2 == 0 { b'D' } else { b'U' }, n as u8, (n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8];
    if !matches!(socket::tcp_send(STACK, handle, &head), Ok(Ok(5))) { return broken(); }
    let (mut at, mut heard) = (0u64, now());
    while n % 2 == 1 && at < PIECE {
        let piece = (PIECE - at).min(4096) as usize;
        for (i, b) in buffer[..piece].iter_mut().enumerate() { *b = byte(n, at + i as u64); }
        match socket::tcp_send(STACK, handle, &buffer[..piece]) {
            Ok(Ok(0)) | Ok(Err(socket::Error::Again)) => if now() - heard > ANSWER_MS { end(5, format_args!("NET: CONNECTION {}: NOTHING TAKEN IN {} S AT {}", n, ANSWER_MS / 1000, at)) },
            Ok(Ok(taken)) => { at += taken as u64; heard = now(); }
            _ => return broken(),
        }
    }
    // The bytes asked for, or the host's word that every byte sent was right.
    let wanted = if n % 2 == 0 { PIECE } else { 2 };
    let mut got = 0u64;
    while got < wanted {
        match socket::tcp_receive(STACK, handle, (wanted - got).min(4096) as u32, &mut buffer) {
            Ok(Ok(0)) | Ok(Err(socket::Error::Again)) => if now() - heard > ANSWER_MS { end(5, format_args!("NET: CONNECTION {}: NOTHING HEARD IN {} S AT {} OF {}", n, ANSWER_MS / 1000, got, wanted)) },
            Ok(Ok(count)) => {
                heard = now();
                for (i, &b) in buffer[..count].iter().enumerate() {
                    let own = if n % 2 == 0 { byte(n, got + i as u64) } else { b"OK"[(got as usize + i).min(1)] };
                    if b != own { end(7, format_args!("NET: CONNECTION {}: BYTE {} IS NOT ITS OWN", n, got + i as u64)); }
                }
                got += count as u64;
            }
            _ => return broken(),
        }
    }
    let _ = socket::close(STACK, handle);
    Some(true)
}

fn net(address: u32, port: u16) -> ! {
    let mut tally = Tally::new("NET");
    for n in 0u32.. {
        let since = now();
        if connection(address, port, n).is_none() { let mut n = n; tally.again(since, || { n = n.wrapping_add(1 << 16); connection(address, port, n) }); }
        tally.units += 1;
        tally.tick();
    }
    end(0, format_args!("NET: DONE"))
}

/// A tone played and the microphone read together, each tenth of a second.
fn sound() -> ! {
    let mut tally = Tally::new("SOUND");
    let wave: [i16; 960] = core::array::from_fn(|i| if i / 48 % 2 == 0 { 3000 } else { -3000 });
    let mut heard = [0i16; 8192];
    let start = |tally: &mut Tally, since: u64| tally.again(since, || (mind::audio::record_start().is_ok() && mind::audio::play(&wave).is_ok()).then_some(()));
    if mind::audio::record_start().is_err() { start(&mut tally, now()); tally.anew = 0; }
    let (mut frames, mut last) = (0u64, now());
    loop {
        let since = now();
        let played = mind::audio::play(&wave);
        let read = mind::audio::record_read(&mut heard);
        match (played, read) {
            (Ok(_), Ok((samples, _))) => { frames += samples as u64 / 2; if samples > 0 { last = now(); } }
            _ => { start(&mut tally, since); last = now(); }
        }
        if now() - last > ANSWER_MS { end(5, format_args!("SOUND: NOTHING CAPTURED IN {} S", ANSWER_MS / 1000)); }
        tally.units = frames / 48_000;
        tally.tick();
        let _ = mind::time::sleep(5);
    }
}

/// The first camera's frames at 320x240, 10 a second; the test pattern's counter goes up with the frames' numbers.
fn camera() -> ! {
    let mut tally = Tally::new("CAMERA");
    const BYTES: usize = 320 * 240 * 4;
    let Some(pages) = Pages::new(BYTES) else { end(1, format_args!("CAMERA: NO MEMORY")) };
    let Ok(cap) = pages.share() else { end(1, format_args!("CAMERA: NOT SHARED")) };
    let open = || matches!(video::open(CAMERA, 0, 320, 240, 10), Ok(Ok(()))).then_some(());
    if open().is_none() { tally.again(now(), open); tally.anew = 0; }
    let mut offset = None::<u32>;
    loop {
        let asked = now();
        let read = mind::ipc::mint(cap, CAP_READ | CAP_WRITE | CAP_GRANT, 0, 0).map(|lent| video::read(CAMERA, BYTES as u32, lent));
        let _ = mind::ipc::revoke(cap);
        match read {
            Ok(Ok(Ok(sequence))) => {
                let pixels = unsafe { core::slice::from_raw_parts(pages.as_slice().as_ptr() as *const u32, BYTES / 4) };
                let ahead = mind::video::counter(320, 240, |x, y| pixels[y * 320 + x]).map(|c| c.wrapping_sub(sequence));
                if ahead.is_none() || offset.is_some() && ahead != offset { end(7, format_args!("CAMERA: FRAME {} IS NOT ITS OWN ({:?} AHEAD, {:?} BEFORE)", sequence, ahead, offset)); }
                (offset, tally.units) = (ahead, tally.units + 1);
                if now() - asked > ANSWER_MS { end(5, format_args!("CAMERA: A FRAME AFTER {} MS", now() - asked)); }
            }
            _ => { let _ = video::close(CAMERA); tally.again(asked, open); offset = None; }
        }
        tally.tick();
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let mut words = mind::process::args_str().split_whitespace();
    match (words.next(), words.next()) {
        (Some("net"), Some(target)) => {
            let parsed = target.split_once(':').and_then(|(a, p)| { let mut parts = a.split('.').map(|b| b.parse::<u8>()); let mut address = 0u32; for _ in 0..4 { address = address << 8 | parts.next()?.ok()? as u32; } Some((address, p.parse::<u16>().ok()?)) });
            match parsed { Some((address, port)) => net(address, port), None => end(2, format_args!("NO ADDRESS IN {}", target)) }
        }
        (Some("sound"), _) => sound(),
        (Some("camera"), _) => camera(),
        _ => end(2, format_args!("USAGE: STREAMS NET A.B.C.D:PORT | SOUND | CAMERA")),
    }
}
